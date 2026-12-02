use std::fs;
use std::path::{Path, PathBuf};

use crate::core::types::MountDeclaration;
use crate::core::types::{EnabledState, QuadletType, RestartPolicy, Workload};
use crate::core::unit::{render_automount_unit, render_mount_unit};

pub(crate) const SOCKET_MANAGED_MARKER: &str = "# managed-by: core-ops";

/// Default Quadlet directory: the managed Quadlet root below the generator's
/// directory (quadlet-artifacts/Quadlet directory placement).
pub const DEFAULT_QUADLET_DIR: &str = "/etc/containers/systemd/core-ops";

#[derive(Debug)]
pub enum QuadletError {
    UnsupportedExtension(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for QuadletError {
    fn from(err: std::io::Error) -> Self {
        QuadletError::Io(err)
    }
}

impl std::fmt::Display for QuadletError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QuadletError::UnsupportedExtension(ext) => {
                write!(f, "unsupported quadlet extension: {}", ext)
            }
            QuadletError::Io(err) => write!(f, "quadlet io error: {}", err),
        }
    }
}

impl std::error::Error for QuadletError {}

/// The Quadlet directory may be absent until core-ops writes its first file,
/// but its parent, the generator's directory, must exist (quadlet-artifacts/
/// Missing Quadlet directory fails). Returns the missing parent, if any.
pub fn missing_quadlet_dir_parent(dir: &Path) -> Option<PathBuf> {
    if dir.is_dir() {
        return None;
    }
    match dir.parent() {
        Some(parent) if !parent.as_os_str().is_empty() && !parent.is_dir() => {
            Some(parent.to_path_buf())
        }
        _ => None,
    }
}

pub fn read_quadlet_dir(dir: &Path) -> Result<Vec<Workload>, QuadletError> {
    Ok(read_quadlet_dir_entries(dir)?
        .into_iter()
        .map(|(_, workload)| workload)
        .collect())
}

/// Like `read_quadlet_dir`, but keeps the host path each workload was read
/// from, so observed-state checks can name the files involved.
pub(crate) fn read_quadlet_dir_entries(
    dir: &Path,
) -> Result<Vec<(PathBuf, Workload)>, QuadletError> {
    let mut entries = Vec::new();
    if !dir.exists() {
        return Ok(entries);
    }
    read_quadlet_dir_inner(dir, &mut entries)?;
    Ok(entries)
}

fn read_quadlet_dir_inner(
    dir: &Path,
    entries: &mut Vec<(PathBuf, Workload)>,
) -> Result<(), QuadletError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                if name.starts_with('.') {
                    continue;
                }
            }
            read_quadlet_dir_inner(&path, entries)?;
            continue;
        }
        let file_name = match path.file_name().and_then(|name| name.to_str()) {
            Some(name) => name,
            None => continue,
        };
        if file_name.starts_with('.') {
            continue;
        }
        match parse_quadlet_name(file_name) {
            // Native units live only in the systemd unit directory; one here
            // is not core-ops's file and is neither observed nor removed
            // (quadlet-artifacts/Quadlet directory scan ignores unsupported
            // files).
            Ok((_, quadlet_type)) if !is_quadlet_input(&quadlet_type) => {
                log::warn!("native unit in quadlet directory: {}", file_name);
                continue;
            }
            Ok(_) => {}
            Err(QuadletError::UnsupportedExtension(ext)) => {
                log::warn!("unsupported quadlet extension: {}", ext);
                continue;
            }
            Err(err) => return Err(err),
        }
        let workload = load_quadlet_file(&path)?;
        entries.push((path, workload));
    }

    Ok(())
}

pub(crate) fn is_quadlet_input(quadlet_type: &QuadletType) -> bool {
    matches!(
        quadlet_type,
        QuadletType::Container | QuadletType::Volume | QuadletType::Network | QuadletType::Pod
    )
}

pub(crate) fn load_quadlet_file(path: &Path) -> Result<Workload, QuadletError> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| QuadletError::UnsupportedExtension("invalid filename".to_string()))?;

    let (name, quadlet_type) = parse_quadlet_name(file_name)?;

    let mut contents = fs::read_to_string(path)?;
    if quadlet_type == QuadletType::Socket {
        contents = normalize_socket_contents(&contents);
    }

    Ok(Workload {
        name,
        quadlet_type,
        quadlet_contents: contents,
        systemd_unit_name: file_name.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    })
}

pub(crate) fn parse_quadlet_name(file_name: &str) -> Result<(String, QuadletType), QuadletError> {
    let path = PathBuf::from(file_name);
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .ok_or_else(|| QuadletError::UnsupportedExtension(file_name.to_string()))?;
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .ok_or_else(|| QuadletError::UnsupportedExtension(file_name.to_string()))?;

    let quadlet_type = match ext {
        "container" => QuadletType::Container,
        "socket" => QuadletType::Socket,
        "pod" => QuadletType::Pod,
        "volume" => QuadletType::Volume,
        "network" => QuadletType::Network,
        "mount" => QuadletType::Mount,
        "automount" => QuadletType::Automount,
        "timer" => QuadletType::Timer,
        "target" => QuadletType::Target,
        "path" => QuadletType::Path,
        "service" => QuadletType::Service,
        _ => return Err(QuadletError::UnsupportedExtension(ext.to_string())),
    };

    Ok((stem.to_string(), quadlet_type))
}

pub(crate) fn normalize_socket_contents(contents: &str) -> String {
    normalize_native_unit_contents(contents)
}

/// Inject the managed-by marker as the first line of a native systemd
/// unit's contents. Used by sockets and (per Codex P1 follow-up) by
/// timer/target/path — the marker enables observed-state stale
/// detection: a unit file present on disk but absent from desired
/// state is identified as a CoreOps leftover and gets `RemoveQuadlet`
/// in the next plan, rather than persisting indefinitely.
pub(crate) fn normalize_native_unit_contents(contents: &str) -> String {
    if contents.contains(SOCKET_MANAGED_MARKER) {
        return contents.to_string();
    }
    format!("{SOCKET_MANAGED_MARKER}\n{contents}")
}

pub fn render_native_mount_units(declaration: &MountDeclaration) -> Vec<(String, String)> {
    let mut units = vec![render_mount_unit(declaration)];
    if let Some(automount) = render_automount_unit(declaration) {
        units.push(automount);
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::sync::Once;

    thread_local! {
        static CAPTURED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// Records warnings per thread, so parallel tests do not see each
    /// other's log lines.
    struct CaptureLogger;

    impl log::Log for CaptureLogger {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Warn
        }

        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) {
                CAPTURED.with(|lines| lines.borrow_mut().push(record.args().to_string()));
            }
        }

        fn flush(&self) {}
    }

    fn capture_warnings<T>(f: impl FnOnce() -> T) -> (T, Vec<String>) {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            log::set_boxed_logger(Box::new(CaptureLogger)).expect("install logger");
            log::set_max_level(log::LevelFilter::Warn);
        });
        CAPTURED.with(|lines| lines.borrow_mut().clear());
        let result = f();
        let lines = CAPTURED.with(|lines| lines.borrow_mut().drain(..).collect());
        (result, lines)
    }

    #[test]
    fn scan_keeps_quadlet_inputs_and_skips_native_units_with_a_warning() {
        let dir = tempfile::tempdir().expect("tempdir");
        for file in [
            "app.container",
            "data.volume",
            "net.network",
            "group.pod",
            "http.socket",
            "backup.timer",
            "srv-data.mount",
        ] {
            fs::write(dir.path().join(file), "[Unit]\n").expect("write unit");
        }

        let (workloads, warnings) = capture_warnings(|| read_quadlet_dir(dir.path()));
        let mut names: Vec<String> = workloads
            .expect("scan")
            .into_iter()
            .map(|workload| workload.systemd_unit_name)
            .collect();
        names.sort();

        assert_eq!(
            names,
            ["app.container", "data.volume", "group.pod", "net.network"]
        );
        let mut warnings = warnings;
        warnings.sort();
        assert_eq!(
            warnings,
            [
                "native unit in quadlet directory: backup.timer",
                "native unit in quadlet directory: http.socket",
                "native unit in quadlet directory: srv-data.mount",
            ]
        );
    }

    #[test]
    fn scan_warns_for_unsupported_files_but_not_dotfiles() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("notes.txt"), "").expect("write notes");
        fs::write(dir.path().join(".keep"), "").expect("write keep");

        let (workloads, warnings) = capture_warnings(|| read_quadlet_dir(dir.path()));

        assert!(workloads.expect("scan").is_empty());
        assert_eq!(warnings, ["unsupported quadlet extension: txt"]);
    }
}
