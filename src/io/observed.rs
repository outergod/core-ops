use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::core::evaluate::dependency_refs_for_workload_state;
use crate::core::types::{
    DesiredState, EnabledState, ManagedObjectKind, NormalizedManagedObject, NormalizedSnapshot,
    ForeignQuadlets, ObservedState, ObservedUnit, QuadletType, RestartPolicy,
    RuntimeVerificationSignal,
    UnitActiveState, Workload,
};
use crate::core::verify::{effective_socket_target_service, socket_accepts_connections};
use crate::io::repo::NATIVE_UNIT_MANAGED_MARKER;
use crate::core::unit::{
    is_template_unit_file, systemd_unit_for_quadlet_file, template_instance_pattern,
    template_unit_parts,
};
use crate::io::quadlet::{
    missing_quadlet_dir_parent, normalize_socket_contents, parse_quadlet_name,
    read_quadlet_dir_entries, QuadletError,
    SOCKET_MANAGED_MARKER,
};
use crate::io::systemd::systemd_unit_dir;

#[derive(Debug)]
pub enum ObservedError {
    MissingQuadletDir(PathBuf),
    SystemdQueryFailed(String),
    DuplicateUnit {
        unit: String,
        first: PathBuf,
        second: PathBuf,
    },
    Quadlet(QuadletError),
    Io(std::io::Error),
}

impl From<QuadletError> for ObservedError {
    fn from(err: QuadletError) -> Self {
        ObservedError::Quadlet(err)
    }
}

impl From<std::io::Error> for ObservedError {
    fn from(err: std::io::Error) -> Self {
        ObservedError::Io(err)
    }
}

impl std::fmt::Display for ObservedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ObservedError::MissingQuadletDir(path) => {
                write!(f, "missing quadlet dir: {}", path.display())
            }
            ObservedError::SystemdQueryFailed(msg) => write!(f, "systemd query failed: {}", msg),
            ObservedError::DuplicateUnit {
                unit,
                first,
                second,
            } => write!(
                f,
                "duplicate observed unit: {}: {} and {}",
                unit,
                first.display(),
                second.display()
            ),
            ObservedError::Quadlet(err) => write!(f, "observed state error: {}", err),
            ObservedError::Io(err) => write!(f, "observed state io error: {}", err),
        }
    }
}

impl std::error::Error for ObservedError {}

pub fn read_observed_state(
    quadlet_dir: &Path,
    desired: Option<&DesiredState>,
    observed_revision_id: Option<String>,
) -> Result<ObservedState, ObservedError> {
    read_observed_state_with_ownership(
        quadlet_dir,
        desired,
        observed_revision_id,
        &QuadletOwnership::default(),
    )
}

/// What decides whether a top-level file is core-ops's own: the object ids
/// of the last-applied baseline (`None` without one) and `--adopt`.
#[derive(Clone, Debug, Default)]
pub struct QuadletOwnership {
    pub baseline: Option<std::collections::BTreeSet<String>>,
    pub adopt: bool,
}

pub fn read_observed_state_with_ownership(
    quadlet_dir: &Path,
    desired: Option<&DesiredState>,
    observed_revision_id: Option<String>,
    ownership: &QuadletOwnership,
) -> Result<ObservedState, ObservedError> {
    if let Some(parent) = missing_quadlet_dir_parent(quadlet_dir) {
        return Err(ObservedError::MissingQuadletDir(parent));
    }

    let quadlet_entries = read_quadlet_dir_entries(quadlet_dir)?;
    let socket_dir = systemd_unit_dir();
    let socket_units = read_socket_units(&socket_dir)?;
    let native_mount_units = desired
        .map(|desired| read_native_mount_units(&socket_dir, desired))
        .transpose()?
        .unwrap_or_default();
    let native_passive_units = desired
        .map(|desired| read_native_passive_units(&socket_dir, desired))
        .transpose()?
        .unwrap_or_default();
    ensure_unique_runtime_units(&quadlet_entries)?;
    let mut workloads: Vec<Workload> = quadlet_entries
        .into_iter()
        .map(|(_, workload)| workload)
        .collect();
    let allowed_socket_dropins = desired.map(desired_socket_dropins).unwrap_or_default();
    let socket_dropins = read_socket_dropins(&socket_dir, &socket_units, &allowed_socket_dropins)?;
    workloads.extend(socket_units);
    workloads.extend(native_mount_units);
    workloads.extend(native_passive_units);
    workloads.extend(socket_dropins);
    if let Some(desired) = desired {
        workloads.extend(read_config_files(&desired.managed_config_roots)?);
    }
    let mut foreign = ForeignQuadlets::default();
    if let Some(desired) = desired {
        foreign = resolve_foreign_quadlets(
            &mut workloads,
            quadlet_dir,
            desired,
            ownership.baseline.as_ref(),
            ownership.adopt,
        )?;
    }
    let systemd = systemctl_available();
    let units = read_systemd_units(&workloads, desired, systemd)?;
    let template_instances = if systemd {
        read_template_instances(&workloads)
    } else {
        BTreeMap::new()
    };

    Ok(ObservedState {
        observed_revision_id,
        units,
        workloads,
        template_instances,
        last_reconcile_id: None,
        host_info: None,
        foreign,
    })
}

/// Two Quadlet files with the same runtime unit (the same file name in two
/// subdirectories, or `data.volume` next to `data-volume.container`) would
/// leave the diff, which indexes by unit, describing only one of them
/// (quadlet-artifacts/Observed unit names are unique). Files in the systemd
/// unit directory are not compared, so a native unit replacing a leftover
/// Quadlet file of the same runtime unit still plans as a migration.
fn ensure_unique_runtime_units(entries: &[(PathBuf, Workload)]) -> Result<(), ObservedError> {
    let mut seen: BTreeMap<String, &PathBuf> = BTreeMap::new();
    for (path, workload) in entries {
        let unit = systemd_unit_for_quadlet_file(&workload.systemd_unit_name);
        if let Some(previous) = seen.insert(unit.clone(), path) {
            let (first, second) = if previous <= path {
                (previous, path)
            } else {
                (path, previous)
            };
            return Err(ObservedError::DuplicateUnit {
                unit,
                first: first.clone(),
                second: second.clone(),
            });
        }
    }
    Ok(())
}

const GENERATOR_ETC_DIR: &str = "/etc/containers/systemd";
const GENERATOR_RUN_DIR: &str = "/run/containers/systemd";
const GENERATOR_USR_DIR: &str = "/usr/share/containers/systemd";

/// Files and drop-in directories outside the Quadlet directory that change
/// what a desired Quadlet artifact runs (quadlet-artifacts/Quadlet
/// interference scan). Keys are artifact file names such as
/// `alpha.container`; paths are sorted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuadletInterference {
    pub shadowing: BTreeMap<String, Vec<PathBuf>>,
    pub dropins: BTreeMap<String, Vec<PathBuf>>,
}

/// The generator search paths to scan: the Quadlet directory's parent, plus
/// `/run` and `/usr/share` only when that parent is the real generator
/// directory, so tests pointing `--quadlet-dir` at a temporary directory stay
/// hermetic.
pub fn interference_scan_roots(quadlet_dir: &Path) -> Vec<PathBuf> {
    let Some(parent) = quadlet_dir
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    else {
        return Vec::new();
    };
    let mut roots = vec![parent.to_path_buf()];
    if parent == Path::new(GENERATOR_ETC_DIR) {
        roots.insert(0, PathBuf::from(GENERATOR_RUN_DIR));
        roots.push(PathBuf::from(GENERATOR_USR_DIR));
    }
    roots
}

/// Read-only scan of `roots` for shadowing files and foreign drop-in
/// directories of the `desired` Quadlet artifact file names. Skips
/// `quadlet_dir` itself, dot-directories and each root's `users/`.
pub fn scan_quadlet_interference(
    roots: &[PathBuf],
    quadlet_dir: &Path,
    desired: &std::collections::BTreeSet<String>,
) -> Result<QuadletInterference, ObservedError> {
    let mut found = QuadletInterference::default();
    for root in roots {
        if root.is_dir() {
            scan_interference_dir(root, true, quadlet_dir, desired, &mut found)?;
        }
    }
    for paths in found
        .shadowing
        .values_mut()
        .chain(found.dropins.values_mut())
    {
        paths.sort();
    }
    Ok(found)
}

fn scan_interference_dir(
    dir: &Path,
    is_root: bool,
    quadlet_dir: &Path,
    desired: &std::collections::BTreeSet<String>,
    found: &mut QuadletInterference,
) -> Result<(), ObservedError> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if entry.file_type()?.is_dir() {
            if name.starts_with('.') || (is_root && name == "users") || path == quadlet_dir {
                continue;
            }
            if let Some(artifact) = name.strip_suffix(".d") {
                if desired.contains(artifact) {
                    found
                        .dropins
                        .entry(artifact.to_string())
                        .or_default()
                        .push(path.clone());
                }
            }
            scan_interference_dir(&path, false, quadlet_dir, desired, found)?;
        } else if desired.contains(name) {
            found
                .shadowing
                .entry(name.to_string())
                .or_default()
                .push(path);
        }
    }
    Ok(())
}

/// Resolves files outside the Quadlet directory against desired state and
/// records the outcome in `observed.foreign` (quadlet-artifacts/Shadowed
/// artifacts are blocked, Foreign drop-ins are reported, Adoption of
/// top-level files, Leftovers of earlier releases).
///
/// `baseline` holds the object ids of the last-applied snapshot, `None`
/// without one. An adopted or leftover top-level file is observed in place of
/// the managed copy, so the diff compares desired state with what the
/// generator actually loads.
fn resolve_foreign_quadlets(
    workloads: &mut Vec<Workload>,
    quadlet_dir: &Path,
    desired: &DesiredState,
    baseline: Option<&std::collections::BTreeSet<String>>,
    adopt: bool,
) -> Result<ForeignQuadlets, ObservedError> {
    let mut foreign = ForeignQuadlets::default();
    // Recorded paths become plan targets that apply resolves on the host, so
    // they must not depend on the working directory.
    let absolute;
    let quadlet_dir = if quadlet_dir.is_absolute() {
        quadlet_dir
    } else {
        absolute = std::env::current_dir()?.join(quadlet_dir);
        absolute.as_path()
    };
    let Some(top_level) = quadlet_dir.parent() else {
        return Ok(foreign);
    };
    let desired_names: std::collections::BTreeSet<String> = desired
        .workloads
        .iter()
        .filter(|workload| crate::io::quadlet::is_quadlet_input(&workload.quadlet_type))
        .map(|workload| workload.systemd_unit_name.clone())
        .collect();
    let in_baseline = |name: &str| baseline.is_some_and(|names| names.contains(name));
    let scan = scan_quadlet_interference(
        &interference_scan_roots(quadlet_dir),
        quadlet_dir,
        &desired_names,
    )?;

    for (name, paths) in &scan.shadowing {
        let top_level_file = paths
            .iter()
            .find(|path| path.parent() == Some(top_level) && paths.len() == 1);
        match top_level_file {
            Some(path) if adopt || in_baseline(name) => {
                let workload = crate::io::quadlet::load_quadlet_file(path)?;
                workloads.retain(|observed| &observed.systemd_unit_name != name);
                workloads.push(workload);
                foreign
                    .adopted
                    .insert(name.clone(), path.display().to_string());
            }
            Some(path) => {
                foreign.blocked.insert(
                    name.clone(),
                    format!("shadowed by {}; rerun with --adopt", path.display()),
                );
            }
            None => {
                // A file outside the top level is never adoptable; name it.
                let path = paths
                    .iter()
                    .find(|path| path.parent() != Some(top_level))
                    .unwrap_or(&paths[0]);
                foreign
                    .blocked
                    .insert(name.clone(), format!("shadowed by {}", path.display()));
            }
        }
    }
    for (name, paths) in &scan.dropins {
        foreign.dropins.insert(
            name.clone(),
            paths
                .iter()
                .map(|path| path.display().to_string())
                .collect(),
        );
    }

    if baseline.is_some() && top_level.is_dir() {
        for entry in std::fs::read_dir(top_level)? {
            let path = entry?.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let is_input = parse_quadlet_name(name)
                .is_ok_and(|(_, kind)| crate::io::quadlet::is_quadlet_input(&kind));
            if !path.is_file() || !is_input || desired_names.contains(name) || !in_baseline(name)
            {
                continue;
            }
            if workloads
                .iter()
                .any(|observed| observed.systemd_unit_name == name)
            {
                foreign
                    .leftover_copies
                    .insert(name.to_string(), path.display().to_string());
                continue;
            }
            workloads.push(crate::io::quadlet::load_quadlet_file(&path)?);
            foreign
                .leftovers
                .insert(name.to_string(), path.display().to_string());
        }
    }
    Ok(foreign)
}

pub fn build_observed_snapshot(
    observed: &ObservedState,
    desired: Option<&DesiredState>,
    scope_id: &str,
) -> NormalizedSnapshot {
    let mut objects: Vec<NormalizedManagedObject> = observed
        .workloads
        .iter()
        .map(|workload| {
            let mut material_fields = std::collections::BTreeMap::new();
            material_fields.insert("name".to_string(), workload.name.clone());
            material_fields.insert("unit_name".to_string(), workload.systemd_unit_name.clone());
            material_fields.insert(
                "quadlet_type".to_string(),
                format!("{:?}", workload.quadlet_type).to_lowercase(),
            );
            material_fields.insert("contents".to_string(), workload.quadlet_contents.clone());
            material_fields.insert(
                "enabled_state".to_string(),
                format!("{:?}", workload.enabled_state).to_lowercase(),
            );
            material_fields.insert(
                "restart_policy".to_string(),
                format!("{:?}", workload.restart_policy).to_lowercase(),
            );
            NormalizedManagedObject {
                object_id: workload.systemd_unit_name.clone(),
                object_kind: kind_for_quadlet_type(&workload.quadlet_type),
                material_fields,
                dependency_refs: desired
                    .map(|desired| dependency_refs_for_workload_state(desired, workload))
                    .unwrap_or_default(),
            }
        })
        .collect();
    objects.sort_by(|a, b| a.object_id.cmp(&b.object_id));
    NormalizedSnapshot {
        revision_id: observed.observed_revision_id.clone(),
        scope_id: scope_id.to_string(),
        objects,
    }
}

pub fn observed_runtime_signals(observed: &ObservedState) -> Vec<RuntimeVerificationSignal> {
    observed
        .units
        .iter()
        .map(|unit| RuntimeVerificationSignal {
            object_id: unit.unit_name.clone(),
            unit_name: Some(unit.unit_name.clone()),
            active_state: Some(format!("{:?}", unit.active_state).to_lowercase()),
            details: None,
        })
        .collect()
}

fn kind_for_quadlet_type(quadlet_type: &QuadletType) -> ManagedObjectKind {
    match quadlet_type {
        QuadletType::Mount => ManagedObjectKind::Mount,
        QuadletType::Automount => ManagedObjectKind::Automount,
        QuadletType::ConfigFile => ManagedObjectKind::RenderedArtifact,
        _ => ManagedObjectKind::QuadletResource,
    }
}

/// Whether a unit directory entry is a symlink. core-ops writes regular
/// files only; links are systemd's (`Alias=` from `systemctl enable`, masks)
/// or the operator's, and following one would report its target's managed
/// marker under another name.
fn is_link(entry: &std::fs::DirEntry) -> Result<bool, ObservedError> {
    Ok(entry.file_type()?.is_symlink())
}

fn read_native_mount_units(
    dir: &Path,
    desired: &DesiredState,
) -> Result<Vec<Workload>, ObservedError> {
    let desired_units = desired_native_mount_unit_names(desired);
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut workloads = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() || is_link(&entry)? {
            continue;
        }
        let Some(unit_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if unit_name.starts_with('.') || !(unit_name.ends_with(".mount") || unit_name.ends_with(".automount")) {
            continue;
        }
        let contents = std::fs::read_to_string(&path)?;
        let is_desired_unit = desired_units.contains(unit_name);
        let is_managed_stale_unit =
            contents.contains("[X-CoreOps]") || contents.contains(NATIVE_UNIT_MANAGED_MARKER);
        if !is_desired_unit && !is_managed_stale_unit {
            continue;
        }
        let quadlet_type = if unit_name.ends_with(".automount") {
            QuadletType::Automount
        } else {
            QuadletType::Mount
        };
        workloads.push(Workload {
            name: Path::new(&unit_name)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(unit_name)
                .to_string(),
            quadlet_type,
            quadlet_contents: contents,
            systemd_unit_name: unit_name.to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        });
    }
    Ok(workloads)
}

/// Read native systemd service / timer / target / path units from the systemd
/// unit dir. Includes a file under either of these conditions:
///
///  - it appears in the desired set (so reconcile pairs it with the
///    desired entry — without this, every reconcile would plan the
///    desired unit as a fresh create, churning write/reload/start
///    indefinitely — Codex P1 on PR #28); or
///  - it carries the managed-by marker injected by
///    `normalize_native_unit_contents` on write but is NO LONGER in
///    desired — a stale CoreOps leftover that the planner needs to
///    surface so it can emit `RemoveQuadlet` / `StopUnit` (Codex P1
///    follow-up: without stale-discovery, removing a *.timer/.target/
///    .path from the source repo leaves the file and runtime unit
///    behind indefinitely).
///
/// User-authored unrelated units in `/etc/systemd/system/` are
/// ignored: they neither match the desired set nor carry the marker.
fn read_native_passive_units(
    dir: &Path,
    desired: &DesiredState,
) -> Result<Vec<Workload>, ObservedError> {
    let desired_units = desired_native_passive_unit_names(desired);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut workloads = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() || is_link(&entry)? {
            continue;
        }
        let Some(unit_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if unit_name.starts_with('.') {
            continue;
        }
        let quadlet_type = if unit_name.ends_with(".timer") {
            QuadletType::Timer
        } else if unit_name.ends_with(".target") {
            QuadletType::Target
        } else if unit_name.ends_with(".path") {
            QuadletType::Path
        } else if unit_name.ends_with(".service") {
            QuadletType::Service
        } else {
            continue;
        };
        let contents = std::fs::read_to_string(&path)?;
        let is_desired = desired_units.contains(unit_name);
        let is_managed_stale = contents.contains(crate::io::quadlet::SOCKET_MANAGED_MARKER);
        if !is_desired && !is_managed_stale {
            continue;
        }
        workloads.push(Workload {
            name: Path::new(&unit_name)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(unit_name)
                .to_string(),
            quadlet_type,
            quadlet_contents: contents,
            systemd_unit_name: unit_name.to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        });
    }
    Ok(workloads)
}

fn desired_native_passive_unit_names(desired: &DesiredState) -> std::collections::BTreeSet<String> {
    desired
        .workloads
        .iter()
        .filter(|w| {
            matches!(
                w.quadlet_type,
                QuadletType::Timer | QuadletType::Target | QuadletType::Path | QuadletType::Service
            )
        })
        .map(|w| w.systemd_unit_name.clone())
        .collect()
}

fn desired_native_mount_unit_names(desired: &DesiredState) -> std::collections::BTreeSet<String> {
    let mut units = std::collections::BTreeSet::new();
    for workload in &desired.workloads {
        if matches!(
            workload.quadlet_type,
            QuadletType::Mount | QuadletType::Automount
        ) {
            units.insert(workload.systemd_unit_name.clone());
            if workload.quadlet_type == QuadletType::Automount {
                let mount_peer = workload
                    .systemd_unit_name
                    .strip_suffix(".automount")
                    .map(|stem| format!("{stem}.mount"));
                if let Some(mount_peer) = mount_peer {
                    units.insert(mount_peer);
                }
            }
        }
    }
    units
}

fn read_socket_units(dir: &Path) -> Result<Vec<Workload>, ObservedError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut workloads = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() || is_link(&entry)? {
            continue;
        }
        let file_name = match path.file_name().and_then(|name| name.to_str()) {
            Some(name) => name,
            None => continue,
        };
        if file_name.starts_with('.') {
            continue;
        }
        if !file_name.ends_with(".socket") {
            continue;
        }
        let contents = std::fs::read_to_string(&path)?;
        if !contents.contains(SOCKET_MANAGED_MARKER) {
            continue;
        }
        let (name, quadlet_type) = parse_quadlet_name(file_name)?;
        if quadlet_type != QuadletType::Socket {
            continue;
        }
        let normalized = normalize_socket_contents(&contents);
        workloads.push(Workload {
            name,
            quadlet_type,
            quadlet_contents: normalized,
            systemd_unit_name: file_name.to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        });
    }

    Ok(workloads)
}

fn read_socket_dropins(
    dir: &Path,
    sockets: &[Workload],
    allowed_dropins: &HashSet<String>,
) -> Result<Vec<Workload>, ObservedError> {
    if allowed_dropins.is_empty() {
        return Ok(Vec::new());
    }
    let mut workloads = Vec::new();
    for socket in sockets {
        let dropin_dir = dir.join(format!("{}.d", socket.systemd_unit_name));
        if !dropin_dir.exists() {
            continue;
        }
        for entry in std::fs::read_dir(dropin_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let file_name = match path.file_name().and_then(|name| name.to_str()) {
                Some(name) if !name.starts_with('.') => name.to_string(),
                _ => continue,
            };
            if !file_name.ends_with(".conf") {
                continue;
            }
            let contents = std::fs::read_to_string(&path)?;
            let unit_name = format!("{}.d/{}", socket.systemd_unit_name, file_name);
            if !allowed_dropins.contains(&unit_name) {
                continue;
            }
            workloads.push(Workload {
                name: unit_name.clone(),
                quadlet_type: QuadletType::SocketDropIn,
                quadlet_contents: contents,
                systemd_unit_name: unit_name,
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            });
        }
    }
    Ok(workloads)
}

fn desired_socket_dropins(desired: &DesiredState) -> HashSet<String> {
    desired
        .workloads
        .iter()
        .filter(|workload| workload.quadlet_type == QuadletType::SocketDropIn)
        .map(|workload| workload.systemd_unit_name.clone())
        .collect()
}

fn read_systemd_units(
    workloads: &[Workload],
    desired: Option<&DesiredState>,
    systemd: bool,
) -> Result<Vec<ObservedUnit>, ObservedError> {
    if !systemd {
        log::warn!("systemctl unavailable; skipping unit discovery");
        return Ok(Vec::new());
    }

    let mut queried = HashSet::new();
    let mut units = Vec::new();
    for workload in workloads {
        if matches!(
            workload.quadlet_type,
            QuadletType::SocketDropIn | QuadletType::ConfigFile
        ) {
            continue;
        }
        // systemd cannot describe a template unit without an instance name
        // (unit-activation/Templates are never queried).
        if is_template_unit_file(&workload.systemd_unit_name) {
            continue;
        }
        let unit_name = systemd_unit_for_quadlet_file(&workload.systemd_unit_name);
        queried.insert(unit_name.clone());
        if let Some(unit) = query_unit_state(&unit_name)? {
            units.push(unit);
        }
    }

    // The service each desired socket activates, even when no managed
    // artifact owns it (quadlet-artifacts/Socket service runtime state is
    // observed). It only feeds the planner's restart sequence.
    for service in desired.map(desired_socket_services).unwrap_or_default() {
        if is_template_unit_file(&service) || !queried.insert(service.clone()) {
            continue;
        }
        if let Some(unit) = query_unit_state(&service)? {
            units.push(unit);
        }
    }

    Ok(units)
}

/// Resolved `Service=` targets of the desired non-template sockets, except
/// accepting sockets, which activate no shared service.
fn desired_socket_services(desired: &DesiredState) -> std::collections::BTreeSet<String> {
    desired
        .workloads
        .iter()
        .filter(|workload| {
            workload.quadlet_type == QuadletType::Socket
                && !is_template_unit_file(&workload.systemd_unit_name)
                && !socket_accepts_connections(workload, &desired.workloads)
        })
        .map(|socket| effective_socket_target_service(socket, &desired.workloads))
        .collect()
}

/// Lists the running instances of every observed template except volume
/// templates, keyed by template file name. A failed listing only warns
/// (unit-activation/Instance discovery failure is not fatal).
fn read_template_instances(workloads: &[Workload]) -> BTreeMap<String, Vec<String>> {
    let mut instances = BTreeMap::new();
    for workload in workloads {
        let template = workload.systemd_unit_name.as_str();
        if workload.quadlet_type == QuadletType::Volume {
            continue;
        }
        let Some(pattern) = template_instance_pattern(template) else {
            continue;
        };
        let listing = run_systemctl_listing(&[
            "list-units",
            "--full",
            "--plain",
            "--no-legend",
            "--no-pager",
            "--state=active,activating,reloading",
            &pattern,
        ]);
        let units = match template_instances_from_listing(template, &listing) {
            Ok(units) if units.is_empty() => continue,
            Ok(units) => units,
            Err(warning) => {
                log::warn!("{warning}");
                continue;
            }
        };
        // A unit loaded from its own unit file is not an instance of the
        // template (unit-activation/Instance with its own unit file).
        let mut args = vec!["show", "--property=Id,FragmentPath", "--"];
        args.extend(units.iter().map(String::as_str));
        match units_loaded_from_template(template, &run_systemctl_listing(&args)) {
            Ok(units) if units.is_empty() => {}
            Ok(units) => {
                instances.insert(template.to_string(), units);
            }
            Err(warning) => log::warn!("{warning}"),
        }
    }
    instances
}

fn run_systemctl_listing(args: &[&str]) -> InstanceListing {
    Command::new("systemctl")
        .args(args)
        .output()
        .map(|output| InstanceListing {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
        .unwrap_or_else(|err| InstanceListing {
            success: false,
            stdout: String::new(),
            stderr: err.to_string(),
        })
}

pub(crate) struct InstanceListing {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Parses `systemctl list-units --plain --no-legend` output into the sorted
/// running instances of `template`. Rows are re-filtered by exact prefix,
/// non-empty instance and suffix, because glob metacharacters or escapes in
/// unit names can make the pattern match more. `Err` carries the warning for
/// a failed listing.
pub(crate) fn template_instances_from_listing(
    template: &str,
    listing: &InstanceListing,
) -> Result<Vec<String>, String> {
    if !listing.success {
        return Err(format!(
            "template instance discovery failed for {template}: {}",
            listing.stderr.trim()
        ));
    }
    let Some((prefix, suffix)) = template_unit_parts(template) else {
        return Ok(Vec::new());
    };
    let mut units: Vec<String> = listing
        .stdout
        .lines()
        .filter_map(|line| {
            let mut columns = line.split_whitespace().skip_while(|c| *c == "●");
            let unit = columns.next()?;
            let _load = columns.next()?;
            let active = columns.next()?;
            let instance = unit.strip_prefix(&prefix)?.strip_suffix(&suffix)?;
            let running = matches!(active, "active" | "activating" | "reloading");
            (running && !instance.is_empty()).then(|| unit.to_string())
        })
        .collect();
    units.sort();
    units.dedup();
    Ok(units)
}

/// Keeps the units of a `systemctl show --property=Id,FragmentPath` listing
/// whose fragment is the template unit itself (`site-build@.service`). A unit
/// with its own unit file has its own fragment and is not an instance.
pub(crate) fn units_loaded_from_template(
    template: &str,
    listing: &InstanceListing,
) -> Result<Vec<String>, String> {
    if !listing.success {
        return Err(format!(
            "template instance discovery failed for {template}: {}",
            listing.stderr.trim()
        ));
    }
    let template_unit = systemd_unit_for_quadlet_file(template);
    let mut units = Vec::new();
    for block in listing.stdout.split("\n\n") {
        let mut id = None;
        let mut fragment = None;
        for line in block.lines() {
            if let Some(value) = line.strip_prefix("Id=") {
                id = Some(value.trim());
            } else if let Some(value) = line.strip_prefix("FragmentPath=") {
                fragment = Some(value.trim());
            }
        }
        if let (Some(id), Some(fragment)) = (id, fragment) {
            let from_template = Path::new(fragment)
                .file_name()
                .is_some_and(|name| name == template_unit.as_str());
            if from_template {
                units.push(id.to_string());
            }
        }
    }
    units.sort();
    units.dedup();
    Ok(units)
}

fn read_config_files(paths: &[String]) -> Result<Vec<Workload>, ObservedError> {
    let mut workloads = Vec::new();
    for config_path in paths {
        let path = Path::new(config_path);
        if !path.exists() {
            continue;
        }
        if path.is_dir() {
            read_config_dir(path, &mut workloads)?;
        } else if path.is_file() {
            let contents = std::fs::read_to_string(path)?;
            workloads.push(Workload {
                name: config_path.clone(),
                quadlet_type: QuadletType::ConfigFile,
                quadlet_contents: contents,
                systemd_unit_name: config_path.clone(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            });
        }
    }
    Ok(workloads)
}

fn read_config_dir(dir: &Path, workloads: &mut Vec<Workload>) -> Result<(), ObservedError> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            read_config_dir(&path, workloads)?;
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let contents = std::fs::read_to_string(&path)?;
        let path_str = path.display().to_string();
        workloads.push(Workload {
            name: path_str.clone(),
            quadlet_type: QuadletType::ConfigFile,
            quadlet_contents: contents,
            systemd_unit_name: path_str,
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        });
    }
    Ok(())
}

fn systemctl_available() -> bool {
    let output = Command::new("systemctl").arg("is-system-running").output();

    match output {
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("System has not been booted with systemd")
                || stderr.contains("Failed to connect to bus")
            {
                return false;
            }
            true
        }
        Err(_) => false,
    }
}

fn query_unit_state(unit: &str) -> Result<Option<ObservedUnit>, ObservedError> {
    let output = Command::new("systemctl")
        .arg("show")
        .arg(unit)
        .arg("--property=ActiveState,UnitFileState,LoadState,Result")
        .arg("--no-page")
        .output()
        .map_err(|err| ObservedError::SystemdQueryFailed(err.to_string()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("could not be found")
            || stderr.contains("not-found")
            || stderr.contains("Failed to connect to bus")
            || stderr.contains("System has not been booted with systemd")
        {
            return Ok(Some(ObservedUnit {
                unit_name: unit.to_string(),
                active_state: UnitActiveState::Inactive,
                enabled_state: EnabledState::Disabled,
                load_state: Some("not-found".to_string()),
                result: None,
                unit_file_state: None,
            }));
        }
        return Err(ObservedError::SystemdQueryFailed(stderr.to_string()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let active = parse_property(&stdout, "ActiveState").unwrap_or("inactive");
    let unit_file_state = parse_property(&stdout, "UnitFileState");
    let enabled = unit_file_state.unwrap_or("disabled");

    Ok(Some(ObservedUnit {
        unit_name: unit.to_string(),
        active_state: map_active_state(active),
        enabled_state: map_enabled_state(enabled),
        load_state: parse_property(&stdout, "LoadState").map(str::to_string),
        result: parse_property(&stdout, "Result").map(str::to_string),
        unit_file_state: unit_file_state.map(str::to_string),
    }))
}

fn parse_property<'a>(output: &'a str, key: &str) -> Option<&'a str> {
    for line in output.lines() {
        if let Some(value) = line.strip_prefix(&format!("{key}=")) {
            return Some(value.trim());
        }
    }
    None
}

fn map_active_state(value: &str) -> UnitActiveState {
    match value {
        "active" => UnitActiveState::Active,
        "failed" => UnitActiveState::Failed,
        _ => UnitActiveState::Inactive,
    }
}

fn map_enabled_state(value: &str) -> EnabledState {
    match value {
        "enabled" => EnabledState::Enabled,
        _ => EnabledState::Disabled,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        read_native_passive_units, template_instances_from_listing, units_loaded_from_template,
        InstanceListing, Workload,
    };

    fn listing(stdout: &str) -> InstanceListing {
        InstanceListing {
            success: true,
            stdout: stdout.to_string(),
            stderr: String::new(),
        }
    }

    #[test]
    fn activating_oneshot_instance_counts_as_running() {
        let out = listing(
            "site-build@main.service loaded activating start start site-build@main\n",
        );
        assert_eq!(
            template_instances_from_listing("site-build@.container", &out),
            Ok(vec!["site-build@main.service".to_string()])
        );
    }

    #[test]
    fn inactive_instances_and_foreign_units_are_excluded() {
        let out = listing(concat!(
            "site-build@old.service loaded inactive dead site-build@old\n",
            "site-build@b.service loaded active running b\n",
            "site-build@a.service loaded reloading reload a\n",
            "site-build@.service loaded active running template\n",
            "site-builder@x.service loaded active running other\n",
            "site-build@x.socket loaded active listening other\n",
        ));
        assert_eq!(
            template_instances_from_listing("site-build@.container", &out),
            Ok(vec![
                "site-build@a.service".to_string(),
                "site-build@b.service".to_string(),
            ])
        );
    }

    #[test]
    fn escaped_instance_names_are_kept_verbatim() {
        let out = listing("lan-network@feature\\x2dx.service loaded active exited lan\n");
        assert_eq!(
            template_instances_from_listing("lan@.network", &out),
            Ok(vec!["lan-network@feature\\x2dx.service".to_string()])
        );
    }

    #[test]
    fn failed_listing_yields_a_warning_naming_the_template() {
        let out = InstanceListing {
            success: false,
            stdout: String::new(),
            stderr: "Failed to list units: Access denied\n".to_string(),
        };
        assert_eq!(
            template_instances_from_listing("site-build@.container", &out),
            Err(
                "template instance discovery failed for site-build@.container: Failed to list units: Access denied"
                    .to_string()
            )
        );
    }
    #[test]
    fn units_with_their_own_fragment_are_not_instances() {
        let out = listing(concat!(
            "Id=site-build@main.service\n",
            "FragmentPath=/run/systemd/generator/site-build@.service\n",
            "\n",
            "Id=site-build@own.service\n",
            "FragmentPath=/run/systemd/generator/site-build@own.service\n",
        ));
        assert_eq!(
            units_loaded_from_template("site-build@.container", &out),
            Ok(vec!["site-build@main.service".to_string()])
        );
        let native = listing(concat!(
            "Id=backup@daily.timer\n",
            "FragmentPath=/etc/systemd/system/backup@daily.timer\n",
            "\n",
            "Id=backup@weekly.timer\n",
            "FragmentPath=/usr/lib/systemd/system/backup@.timer\n",
        ));
        assert_eq!(
            units_loaded_from_template("backup@.timer", &native),
            Ok(vec!["backup@weekly.timer".to_string()])
        );
    }

    #[test]
    fn failed_fragment_query_yields_a_warning_naming_the_template() {
        let out = InstanceListing {
            success: false,
            stdout: String::new(),
            stderr: "Access denied\n".to_string(),
        };
        assert_eq!(
            units_loaded_from_template("backup@.timer", &out),
            Err("template instance discovery failed for backup@.timer: Access denied".to_string())
        );
    }

    use crate::core::types::{
        Boundaries, BoundaryScope, DesiredState, EnabledState, Invariant, QuadletType,
        RestartPolicy,
    };
    use super::{interference_scan_roots, scan_quadlet_interference};
    use std::path::{Path, PathBuf};

    fn workload(unit_name: &str, kind: QuadletType) -> Workload {
        Workload {
            name: unit_name.split('.').next().unwrap_or("").to_string(),
            quadlet_type: kind,
            quadlet_contents: String::new(),
            systemd_unit_name: unit_name.to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        }
    }

    fn desired_with(workloads: Vec<Workload>) -> DesiredState {
        DesiredState {
            repository_ref: "repo".to_string(),
            revision_id: "rev".to_string(),
            requested_repository: None,
            requested_ref: None,
            workloads,
            mount_declarations: Vec::new(),
            mount_dependencies: Vec::new(),
            managed_config_paths: Vec::new(),
            managed_config_roots: Vec::new(),
            invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
            boundaries: Boundaries {
                scopes: vec![BoundaryScope::QuadletSystemd],
            },
        }
    }

    // ---- quadlet-artifacts/Quadlet interference scan ----

    #[test]
    fn interference_scan_finds_shadowing_files_and_dropins_only() {
        let root = tempfile::tempdir().expect("tempdir");
        let base = root.path();
        let managed = base.join("core-ops");
        for dir in ["core-ops", "other-tool", "users", ".hidden", "alpha.container.d"] {
            std::fs::create_dir_all(base.join(dir)).expect("mkdir");
        }
        for file in [
            "alpha.container",
            "other-tool/alpha.container",
            "users/alpha.container",
            ".hidden/alpha.container",
            "core-ops/alpha.container",
            "alpha.container.d/override.conf",
            "guest.container",
        ] {
            std::fs::write(base.join(file), "[Container]\n").expect("write");
        }
        let desired: std::collections::BTreeSet<String> =
            ["alpha.container".to_string()].into_iter().collect();

        let found =
            scan_quadlet_interference(&[base.to_path_buf()], &managed, &desired).expect("scan");

        assert_eq!(
            found.shadowing.get("alpha.container"),
            Some(&vec![
                base.join("alpha.container"),
                base.join("other-tool/alpha.container"),
            ])
        );
        assert_eq!(found.shadowing.len(), 1, "{found:?}");
        assert_eq!(
            found.dropins.get("alpha.container"),
            Some(&vec![base.join("alpha.container.d")])
        );
        assert_eq!(found.dropins.len(), 1, "{found:?}");
    }

    #[test]
    fn interference_scan_stays_within_test_directories() {
        assert_eq!(
            interference_scan_roots(Path::new("/tmp/t/core-ops")),
            vec![PathBuf::from("/tmp/t")]
        );
        assert_eq!(
            interference_scan_roots(Path::new("/etc/containers/systemd/core-ops")),
            vec![
                PathBuf::from("/run/containers/systemd"),
                PathBuf::from("/etc/containers/systemd"),
                PathBuf::from("/usr/share/containers/systemd"),
            ]
        );
    }

    #[test]
    fn passive_units_with_managed_marker_surface_when_dropped_from_desired() {
        // Codex P1 follow-up on PR #28: stale CoreOps-managed
        // *.timer/*.target/*.path units must surface in observed
        // state even after they've been dropped from desired, so the
        // planner can emit RemoveQuadlet / StopUnit. Detected via the
        // managed-by marker that workload_from_artifact injects on
        // write.
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("backup.timer"),
            "# managed-by: core-ops\n[Timer]\nOnCalendar=hourly\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("readiness.target"),
            "# managed-by: core-ops\n[Unit]\nDescription=ready\n",
        )
        .unwrap();
        // A user-authored timer without the marker, NOT in desired.
        // Must be ignored (we can't tell it's CoreOps-managed; safer
        // to leave alone than risk removing operator content).
        std::fs::write(
            dir.path().join("user-thing.timer"),
            "[Timer]\nOnCalendar=daily\n",
        )
        .unwrap();

        // Desired set is EMPTY — the operator removed every passive
        // unit from the source repo. The two CoreOps-marked files
        // must surface as observed (stale workloads) so the planner
        // emits removal actions; user-thing.timer must not.
        let desired = desired_with(Vec::new());
        let observed = read_native_passive_units(dir.path(), &desired).expect("scan");

        let names: Vec<&str> = observed
            .iter()
            .map(|w| w.systemd_unit_name.as_str())
            .collect();
        assert!(names.contains(&"backup.timer"), "stale marked timer must surface");
        assert!(
            names.contains(&"readiness.target"),
            "stale marked target must surface"
        );
        assert!(
            !names.contains(&"user-thing.timer"),
            "unmarked user unit must NOT surface as stale: {names:?}"
        );
    }

    #[test]
    fn passive_units_match_observed_disk_files_to_desired() {
        // Codex P1 on PR #28: without this scan, every reconcile plans
        // desired timer/target/path entries as fresh creates because the
        // observed-state reader didn't know to look for them.
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("backup.timer"),
            "[Timer]\nOnCalendar=hourly\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("readiness.target"),
            "[Unit]\nDescription=ready\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("inbox.path"),
            "[Path]\nPathChanged=/var/lib/inbox\n",
        )
        .unwrap();
        // A user-authored timer NOT in desired must be ignored to avoid
        // polluting observed-state with unrelated units.
        std::fs::write(
            dir.path().join("user-thing.timer"),
            "[Timer]\nOnCalendar=daily\n",
        )
        .unwrap();

        let desired = desired_with(vec![
            workload("backup.timer", QuadletType::Timer),
            workload("readiness.target", QuadletType::Target),
            workload("inbox.path", QuadletType::Path),
        ]);
        let observed = read_native_passive_units(dir.path(), &desired).expect("scan");

        let names: Vec<&str> = observed
            .iter()
            .map(|w| w.systemd_unit_name.as_str())
            .collect();
        assert!(names.contains(&"backup.timer"));
        assert!(names.contains(&"readiness.target"));
        assert!(names.contains(&"inbox.path"));
        assert!(
            !names.contains(&"user-thing.timer"),
            "non-desired user-authored unit must NOT enter observed: {names:?}"
        );

        // The observed entries must carry the right QuadletType so the
        // diff layer pairs them with desired correctly.
        let timer = observed
            .iter()
            .find(|w| w.systemd_unit_name == "backup.timer")
            .unwrap();
        assert_eq!(timer.quadlet_type, QuadletType::Timer);
    }
}
