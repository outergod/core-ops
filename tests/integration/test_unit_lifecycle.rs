use std::fs;
use std::path::{Path, PathBuf};

use crate::integration::env_lock::path_lock;
use core_ops::core::types::{
    EnabledState, PlanAction, PlanActionType, ReconciliationPlan, RestartPolicy, Workload,
};
use core_ops::io::apply::apply_plan;

fn temp_dir(prefix: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    path.push(format!("{}_{}", prefix, nanos));
    path
}

fn write_systemctl_stub(dir: &Path, log_path: &Path) -> PathBuf {
    let bin_path = dir.join("systemctl");
    let script = format!(
        "#!/bin/sh\n\n\
echo \"$@\" >> \"{}\"\n\
exit 0\n",
        log_path.display()
    );
    fs::write(&bin_path, script).expect("write systemctl stub");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&bin_path).expect("metadata").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&bin_path, perms).expect("chmod");
    }
    bin_path
}

#[test]
fn apply_executes_unit_lifecycle_actions() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = temp_dir("core_ops_lifecycle");
    fs::create_dir_all(&temp).expect("temp dir");

    let log_path = temp.join("systemctl.log");
    write_systemctl_stub(&temp, &log_path);

    let old_path = std::env::var("PATH").unwrap_or_default();
    let new_path = format!("{}:{}", temp.display(), old_path);
    std::env::set_var("PATH", new_path);
    let _guard = PathGuard { previous: old_path };

    let quadlet_dir = temp.join("quadlets").join("core-ops");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");

    let workload = Workload {
        name: "alpha".to_string(),
        quadlet_type: core_ops::core::types::QuadletType::Container,
        quadlet_contents: "[Container]\nImage=alpine".to_string(),
        systemd_unit_name: "alpha.container".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };

    let plan = ReconciliationPlan {
        plan_id: "plan:test".to_string(),
        desired_revision_id: "rev".to_string(),
        observed_revision_id: None,
        actions: vec![
            action(PlanActionType::WriteQuadlet, "alpha.container"),
            action(PlanActionType::ReloadSystemd, "alpha.container"),
            action(PlanActionType::StartUnit, "alpha.container"),
            action(PlanActionType::StopUnit, "alpha.container"),
        ],
        safety_checks: Vec::new(),
        expected_outcomes: Vec::new(),
    };

    let result = apply_plan(&plan, &[workload], &quadlet_dir, true);
    assert!(result.is_ok());

    let log_contents = fs::read_to_string(&log_path).expect("read log");
    assert!(log_contents.contains("daemon-reload"));
    assert!(log_contents.contains("start alpha.service"));
    assert!(log_contents.contains("stop alpha.service"));
}

#[test]
fn apply_preserves_start_restart_order() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = temp_dir("core_ops_order");
    fs::create_dir_all(&temp).expect("temp dir");

    let log_path = temp.join("systemctl.log");
    write_systemctl_stub(&temp, &log_path);

    let old_path = std::env::var("PATH").unwrap_or_default();
    let new_path = format!("{}:{}", temp.display(), old_path);
    std::env::set_var("PATH", new_path);
    let _guard = PathGuard { previous: old_path };

    let quadlet_dir = temp.join("quadlets").join("core-ops");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");

    let dep = Workload {
        name: "dep".to_string(),
        quadlet_type: core_ops::core::types::QuadletType::Container,
        quadlet_contents: "[Container]\nImage=alpine".to_string(),
        systemd_unit_name: "dep.container".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    let svc = Workload {
        name: "svc".to_string(),
        quadlet_type: core_ops::core::types::QuadletType::Container,
        quadlet_contents: "[Container]\nImage=alpine".to_string(),
        systemd_unit_name: "svc.container".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };

    let plan = ReconciliationPlan {
        plan_id: "plan:test".to_string(),
        desired_revision_id: "rev".to_string(),
        observed_revision_id: None,
        actions: vec![
            action(PlanActionType::WriteQuadlet, "dep.container"),
            action(PlanActionType::WriteQuadlet, "svc.container"),
            action(PlanActionType::ReloadSystemd, "dep.container"),
            action(PlanActionType::ReloadSystemd, "svc.container"),
            action(PlanActionType::StartUnit, "dep.container"),
            action(PlanActionType::RestartUnit, "svc.container"),
        ],
        safety_checks: Vec::new(),
        expected_outcomes: Vec::new(),
    };

    let result = apply_plan(&plan, &[dep, svc], &quadlet_dir, true);
    assert!(result.is_ok());

    let log_contents = fs::read_to_string(&log_path).expect("read log");
    let start_idx = log_contents.find("start dep.service").expect("start");
    let restart_idx = log_contents.find("restart svc.service").expect("restart");
    assert!(start_idx < restart_idx);
}

#[test]
fn apply_fails_before_writing_when_runtime_unit_target_is_invalid() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = temp_dir("core_ops_invalid_runtime_target");
    fs::create_dir_all(&temp).expect("temp dir");

    let log_path = temp.join("systemctl.log");
    write_systemctl_stub(&temp, &log_path);

    let old_path = std::env::var("PATH").unwrap_or_default();
    let new_path = format!("{}:{}", temp.display(), old_path);
    std::env::set_var("PATH", new_path);
    let _guard = PathGuard { previous: old_path };

    let quadlet_dir = temp.join("quadlets").join("core-ops");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");

    let workload = Workload {
        name: "alpha".to_string(),
        quadlet_type: core_ops::core::types::QuadletType::Container,
        quadlet_contents: "[Container]\nImage=alpine".to_string(),
        systemd_unit_name: "alpha.container".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };

    let plan = ReconciliationPlan {
        plan_id: "plan:test".to_string(),
        desired_revision_id: "rev".to_string(),
        observed_revision_id: None,
        actions: vec![
            action(PlanActionType::WriteQuadlet, "alpha.container"),
            action(PlanActionType::StartUnit, "missing.network"),
        ],
        safety_checks: Vec::new(),
        expected_outcomes: Vec::new(),
    };

    let err = apply_plan(&plan, &[workload], &quadlet_dir, true)
        .err()
        .expect("should fail");
    assert!(err.to_string().contains("missing workload"));
    assert!(!quadlet_dir.join("alpha.container").exists());
}

fn action(action_type: PlanActionType, target: &str) -> PlanAction {
    PlanAction {
        action_type,
        target: target.to_string(),
        preconditions: Vec::new(),
        postconditions: Vec::new(),
    }
}

struct PathGuard {
    previous: String,
}

impl Drop for PathGuard {
    fn drop(&mut self) {
        std::env::set_var("PATH", &self.previous);
    }
}

// ── Socket start and restart sequence (quadlet-artifacts) ──

const MARKER: &str = "# managed-by: core-ops\n";
const TRAEFIK_V1: &str = "[Socket]\nListenStream=8080\n";
const TRAEFIK_V2: &str = "[Socket]\nListenStream=127.0.0.1:8080\n";
const TRAEFIK_CONTAINER: &str = "[Container]\nImage=docker.io/library/traefik:v3\n\n[Unit]\nAfter=traefik.socket\n\n[Service]\nSockets=traefik.socket\n";

/// A host whose `traefik.socket` is managed with `TRAEFIK_V1`, and whose
/// `systemctl` logs every call and reports `traefik.service` in
/// `service_state` and every other unit active.
struct SocketHost {
    _path: PathGuard,
    _unit_dir: UnitDirGuard,
    root: PathBuf,
    log_path: PathBuf,
    quadlets: PathBuf,
}

fn socket_host(prefix: &str, service_state: &str, fail_service_start: bool) -> SocketHost {
    let root = temp_dir(prefix);
    let systemd = root.join("systemd");
    let quadlets = root.join("quadlets").join("core-ops");
    fs::create_dir_all(&systemd).expect("systemd dir");
    fs::create_dir_all(&quadlets).expect("quadlet dir");
    fs::write(systemd.join("traefik.socket"), format!("{MARKER}{TRAEFIK_V1}")).expect("socket");

    let log_path = root.join("systemctl.log");
    let fail = if fail_service_start {
        "if [ \"$1\" = start ] && [ \"$2\" = traefik.service ]; then\n  echo \"Job for traefik.service failed.\" >&2\n  exit 1\nfi\n"
    } else {
        ""
    };
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> \"{log}\"\n{fail}if [ \"$1\" = show ]; then\n  if [ \"$2\" = traefik.service ]; then\n    echo ActiveState={service_state}\n  else\n    echo ActiveState=active\n  fi\n  echo UnitFileState=enabled\nfi\nexit 0\n",
        log = log_path.display()
    );
    let bin = root.join("systemctl");
    fs::write(&bin, script).expect("write stub");
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let previous = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", root.display(), previous));
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd);
    SocketHost {
        _path: PathGuard { previous },
        _unit_dir: UnitDirGuard,
        root,
        log_path,
        quadlets,
    }
}

impl SocketHost {
    /// Mutating systemctl calls in order, without state queries.
    fn mutations(&self) -> Vec<String> {
        fs::read_to_string(&self.log_path)
            .unwrap_or_default()
            .lines()
            .filter(|line| {
                !line.starts_with("show") && !line.starts_with("is-system-running")
                    && !line.starts_with("list-units")
            })
            .map(str::to_string)
            .collect()
    }
}

struct UnitDirGuard;

impl Drop for UnitDirGuard {
    fn drop(&mut self) {
        std::env::remove_var("CORE_OPS_SYSTEMD_UNIT_DIR");
    }
}

fn traefik_desired() -> core_ops::core::types::DesiredState {
    use core_ops::core::types::{Boundaries, BoundaryScope, DesiredState, Invariant, QuadletType};
    DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![Workload {
            name: "traefik".to_string(),
            quadlet_type: QuadletType::Socket,
            quadlet_contents: format!("{MARKER}{TRAEFIK_V2}"),
            systemd_unit_name: "traefik.socket".to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        }],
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

/// Observes the stubbed host, plans and applies the changed socket.
fn apply_changed_socket(host: &SocketHost) {
    use core_ops::io::apply::apply_plan_with_desired;
    use core_ops::io::observed::read_observed_state;
    let desired = traefik_desired();
    let observed = read_observed_state(&host.quadlets, Some(&desired), None).expect("observed");
    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");
    apply_plan_with_desired(&plan, &desired, &host.quadlets, true).expect("apply");
}

#[test]
fn apply_brackets_a_socket_restart_with_its_running_service() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = socket_host("core_ops_socket_active", "active", false);
    apply_changed_socket(&host);
    assert_eq!(
        host.mutations(),
        vec![
            "daemon-reload",
            "stop traefik.service",
            "restart traefik.socket",
            "start traefik.service",
        ]
    );
}

#[test]
fn apply_restarts_only_the_socket_when_its_service_is_inactive() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = socket_host("core_ops_socket_inactive", "inactive", false);
    apply_changed_socket(&host);
    assert_eq!(
        host.mutations(),
        vec!["daemon-reload", "restart traefik.socket"]
    );
}

/// Runs a live `core-ops apply` of a source repository whose
/// `traefik.socket` listens on `TRAEFIK_V2`, next to an unchanged
/// socket-activated `traefik.container` that is already on the host.
fn live_apply(
    host: &SocketHost,
) -> (
    Result<core_ops::cli::apply::ApplyReportBundle, core_ops::core::errors::CoreError>,
    String,
) {
    use core_ops::cli::apply::{apply_with_report_streaming, ApplyTarget};
    use core_ops::cli::report::ApplyHumanMode;
    use core_ops::io::repo::HOST_OVERRIDE_ENV;
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = host.root.join("repo");
    let svc = repo.join("services/traefik/systemd");
    fs::create_dir_all(&svc).expect("service dir");
    fs::write(svc.join("traefik.socket"), TRAEFIK_V2).expect("socket");
    let quadlet = repo.join("services/traefik/quadlet");
    fs::create_dir_all(&quadlet).expect("quadlet dir");
    fs::write(quadlet.join("traefik.container"), TRAEFIK_CONTAINER).expect("container");
    fs::write(host.quadlets.join("traefik.container"), TRAEFIK_CONTAINER).expect("host container");
    fs::create_dir_all(repo.join("hosts/example-host")).expect("hosts");
    fs::write(
        repo.join("hosts/example-host/host.yaml"),
        "host: example-host\nservices:\n  - traefik\n",
    )
    .expect("host.yaml");
    let rev = crate::integration::source_repo_support::git_init_commit(&repo);

    let mut transcript = String::new();
    let result = apply_with_report_streaming(
        &ApplyTarget::initd(repo.to_str().unwrap(), &rev, None),
        &host.quadlets,
        true,
        false,
        ApplyHumanMode::Default,
        |chunk| transcript.push_str(chunk),
    );
    (result, strip_ansi(&transcript))
}

fn strip_ansi(value: &str) -> String {
    let mut output = String::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            output.push(ch);
        }
    }
    output
}

#[test]
fn live_apply_reports_the_restart_sequence_on_the_socket_entry() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = crate::integration::source_repo_support::HostGuard::capture();
    let host = socket_host("core_ops_socket_live", "active", false);
    let (result, transcript) = live_apply(&host);
    let output = result.unwrap_or_else(|err| panic!("apply failed: {err}\n{transcript}"));

    assert_eq!(output.result.run.summary, "converged", "{transcript}");
    assert!(transcript.contains("socket/traefik.socket"), "{transcript}");
    let updating = transcript.find("updating...").unwrap_or_else(|| panic!("{transcript}"));
    let updated = transcript.rfind("updated").unwrap_or_else(|| panic!("{transcript}"));
    assert!(updating < updated, "{transcript}");
    assert!(!transcript.contains("traefik.service"), "{transcript}");
    let log = host.mutations();
    let stop = log.iter().position(|l| l == "stop traefik.service").expect("stop");
    let restart = log.iter().position(|l| l == "restart traefik.socket").expect("restart");
    let start = log.iter().position(|l| l == "start traefik.service").expect("start");
    assert!(stop < restart && restart < start, "{log:?}");

    // The unchanged socket-activated container is not reported as restarted
    // (quadlet-artifacts/Socket changes restart no dependents).
    assert!(
        transcript.contains("\n1 update • 1 unchanged\n"),
        "{transcript}"
    );
    let machine: serde_json::Value =
        serde_json::from_str(&output.machine_report).expect("json");
    assert_eq!(machine["summary"]["changed_count"], 1, "{machine}");
    let events = machine["events"].as_array().expect("events");
    assert!(
        !events.iter().any(|event| {
            event["object"]["name"] == "traefik.container" && event["state"] == "restarted"
        }),
        "{machine}"
    );
}

#[test]
fn live_apply_reports_a_failed_service_start_on_the_socket_entry() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = crate::integration::source_repo_support::HostGuard::capture();
    let host = socket_host("core_ops_socket_live_fail", "active", true);
    let (result, transcript) = live_apply(&host);

    assert!(result.is_err(), "apply must fail: {transcript}");
    let block_at = transcript
        .find("socket/traefik.socket")
        .unwrap_or_else(|| panic!("{transcript}"));
    let block = &transcript[block_at..];
    assert!(block.contains("failed"), "{transcript}");
    assert!(block.contains("(service traefik.service)"), "{transcript}");
}

// ── On-demand units (unit-activation) ──

const FETCH_CONTAINER: &str = "[Container]\nImage=docker.io/library/alpine\nExec=true\n\n[Service]\nType=oneshot\n";
const FETCH_TIMER: &str = "[Timer]\nOnActiveSec=1d\nUnit=site-fetch.service\n\n[Install]\nWantedBy=timers.target\n";

/// A host whose `systemctl` logs every call and reports `site-fetch.service`
/// with `fetch_state` (`ActiveState LoadState Result`), and every other unit
/// active, loaded and successful.
fn on_demand_host(prefix: &str, fetch_state: [&str; 3]) -> SocketHost {
    let root = temp_dir(prefix);
    let systemd = root.join("systemd");
    let quadlets = root.join("quadlets").join("core-ops");
    fs::create_dir_all(&systemd).expect("systemd dir");
    fs::create_dir_all(&quadlets).expect("quadlet dir");
    let log_path = root.join("systemctl.log");
    let [active, load, result] = fetch_state;
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> \"{log}\"\nif [ \"$1\" = show ]; then\n  if [ \"$2\" = site-fetch.service ]; then\n    printf 'ActiveState={active}\\nUnitFileState=static\\nLoadState={load}\\nResult={result}\\n'\n  else\n    printf 'ActiveState=active\\nUnitFileState=enabled\\nLoadState=loaded\\nResult=success\\n'\n  fi\nfi\nexit 0\n",
        log = log_path.display()
    );
    let bin = root.join("systemctl");
    fs::write(&bin, script).expect("write stub");
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let previous = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", root.display(), previous));
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd);
    SocketHost {
        _path: PathGuard { previous },
        _unit_dir: UnitDirGuard,
        root,
        log_path,
        quadlets,
    }
}

fn site_fetch_workloads() -> Vec<Workload> {
    use core_ops::core::types::QuadletType;
    vec![
        Workload {
            name: "site-fetch".to_string(),
            quadlet_type: QuadletType::Container,
            quadlet_contents: FETCH_CONTAINER.to_string(),
            systemd_unit_name: "site-fetch.container".to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        },
        Workload {
            name: "site-fetch".to_string(),
            quadlet_type: QuadletType::Timer,
            quadlet_contents: FETCH_TIMER.to_string(),
            systemd_unit_name: "site-fetch.timer".to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        },
    ]
}

#[test]
fn observation_reads_load_state_and_result() {
    use core_ops::core::types::{Boundaries, BoundaryScope, DesiredState, Invariant, UnitActiveState};
    use core_ops::io::observed::read_observed_state;
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = on_demand_host("core_ops_on_demand_observe", ["failed", "loaded", "exit-code"]);
    fs::write(host.quadlets.join("site-fetch.container"), FETCH_CONTAINER).expect("container");
    fs::write(
        host.root.join("systemd/site-fetch.timer"),
        format!("{MARKER}{FETCH_TIMER}"),
    )
    .expect("timer");
    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: site_fetch_workloads(),
        mount_declarations: Vec::new(),
        mount_dependencies: Vec::new(),
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };
    let observed = read_observed_state(&host.quadlets, Some(&desired), None).expect("observed");

    let fetch = observed
        .units
        .iter()
        .find(|unit| unit.unit_name == "site-fetch.service")
        .expect("site-fetch.service observed");
    assert_eq!(fetch.active_state, UnitActiveState::Failed);
    assert_eq!(fetch.load_state.as_deref(), Some("loaded"));
    assert_eq!(fetch.result.as_deref(), Some("exit-code"));
    let timer = observed
        .units
        .iter()
        .find(|unit| unit.unit_name == "site-fetch.timer")
        .expect("site-fetch.timer observed");
    assert_eq!(timer.load_state.as_deref(), Some("loaded"));
    assert_eq!(timer.result.as_deref(), Some("success"));
    let log = fs::read_to_string(&host.log_path).expect("log");
    assert!(
        log.contains("show site-fetch.service --property=ActiveState,UnitFileState,LoadState,Result"),
        "{log}"
    );
}

/// Runs a live `core-ops apply` of a source repository with
/// `site-fetch.container` and its `site-fetch.timer`.
fn live_apply_site_fetch(
    host: &SocketHost,
) -> (
    Result<core_ops::cli::apply::ApplyReportBundle, core_ops::core::errors::CoreError>,
    String,
) {
    use core_ops::cli::apply::{apply_with_report_streaming, ApplyTarget};
    use core_ops::cli::report::ApplyHumanMode;
    use core_ops::io::repo::HOST_OVERRIDE_ENV;
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = host.root.join("repo");
    if !repo.exists() {
        let quadlet = repo.join("services/pipeline/quadlet");
        let systemd = repo.join("services/pipeline/systemd");
        fs::create_dir_all(&quadlet).expect("quadlet dir");
        fs::create_dir_all(&systemd).expect("systemd dir");
        fs::write(quadlet.join("site-fetch.container"), FETCH_CONTAINER).expect("container");
        fs::write(systemd.join("site-fetch.timer"), FETCH_TIMER).expect("timer");
        fs::create_dir_all(repo.join("hosts/example-host")).expect("hosts");
        fs::write(
            repo.join("hosts/example-host/host.yaml"),
            "host: example-host\nservices:\n  - pipeline\n",
        )
        .expect("host.yaml");
    }
    let rev = crate::integration::source_repo_support::git_init_commit(&repo);

    let mut transcript = String::new();
    let result = apply_with_report_streaming(
        &ApplyTarget::initd(repo.to_str().unwrap(), &rev, Some(host.root.join("status.json"))),
        &host.quadlets,
        true,
        false,
        ApplyHumanMode::Default,
        |chunk| transcript.push_str(chunk),
    );
    (result, strip_ansi(&transcript))
}

#[test]
fn live_apply_starts_the_timer_but_never_its_on_demand_service() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = crate::integration::source_repo_support::HostGuard::capture();
    let host = on_demand_host("core_ops_on_demand_live", ["inactive", "loaded", "success"]);

    let (result, transcript) = live_apply_site_fetch(&host);
    let output = result.unwrap_or_else(|err| panic!("apply failed: {err}\n{transcript}"));
    assert_eq!(output.result.run.summary, "converged", "{transcript}");
    let first = host.mutations();
    assert!(first.contains(&"start site-fetch.timer".to_string()), "{first:?}");
    assert!(
        !first.iter().any(|call| call.contains("site-fetch.service") && !call.starts_with("show")),
        "{first:?}"
    );

    let (result, transcript) = live_apply_site_fetch(&host);
    let output = result.unwrap_or_else(|err| panic!("second apply failed: {err}\n{transcript}"));
    assert_eq!(output.result.run.summary, "converged", "{transcript}");
    let second = host.mutations()[first.len()..].to_vec();
    assert!(
        !second.iter().any(|call| call.starts_with("start") || call.starts_with("restart")),
        "{second:?}"
    );
}

// ── Native unit enablement (unit-activation) ──

/// A host whose `systemctl` logs every call, reports each unit in `states`
/// (`unit`, `ActiveState`, `UnitFileState`) as given and every other unit
/// active and enabled, and fails every call whose first two arguments match
/// `fail` (such as `reenable site-fetch.timer`).
fn native_host(prefix: &str, states: &[(&str, &str, &str)], fail: Option<&str>) -> SocketHost {
    let root = temp_dir(prefix);
    let systemd = root.join("systemd");
    let quadlets = root.join("quadlets").join("core-ops");
    fs::create_dir_all(&systemd).expect("systemd dir");
    fs::create_dir_all(&quadlets).expect("quadlet dir");
    let log_path = root.join("systemctl.log");
    let cases: String = states
        .iter()
        .map(|(unit, active, file_state)| {
            format!("    {unit}) printf 'ActiveState={active}\\nUnitFileState={file_state}\\nLoadState=loaded\\nResult=success\\n' ;;\n")
        })
        .collect();
    let fail = fail
        .map(|call| {
            format!("if [ \"$1 $2\" = \"{call}\" ]; then\n  echo \"Failed to {call}.\" >&2\n  exit 1\nfi\n")
        })
        .unwrap_or_default();
    // A disable that still finds the unit file records it in `disabled-with-file`.
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> \"{log}\"\n{fail}if [ \"$1\" = disable ] && [ -e \"{systemd}/$2\" ]; then\n  echo \"$2\" >> \"{root}/disabled-with-file\"\nfi\nif [ \"$1\" = show ]; then\n  case \"$2\" in\n{cases}    *) printf 'ActiveState=active\\nUnitFileState=enabled\\nLoadState=loaded\\nResult=success\\n' ;;\n  esac\nfi\nexit 0\n",
        log = log_path.display(),
        systemd = systemd.display(),
        root = root.display(),
    );
    let bin = root.join("systemctl");
    fs::write(&bin, script).expect("write stub");
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let previous = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", root.display(), previous));
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd);
    SocketHost {
        _path: PathGuard { previous },
        _unit_dir: UnitDirGuard,
        root,
        log_path,
        quadlets,
    }
}

fn desired_with(workloads: Vec<Workload>) -> core_ops::core::types::DesiredState {
    use core_ops::core::types::{Boundaries, BoundaryScope, DesiredState, Invariant};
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
        invariants: vec![
            core_ops::core::types::Invariant::BoundariesDeclared,
            Invariant::DeterministicPlan,
        ],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    }
}

fn timer_workload(unit: &str, contents: &str) -> Workload {
    Workload {
        name: unit.trim_end_matches(".timer").to_string(),
        quadlet_type: core_ops::core::types::QuadletType::Timer,
        quadlet_contents: contents.to_string(),
        systemd_unit_name: unit.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

#[test]
fn observation_keeps_the_raw_unit_file_state() {
    use core_ops::io::observed::read_observed_state;
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let states = [
        ("masked.timer", "inactive", "masked"),
        ("disabled.timer", "active", "disabled"),
        ("enabled.timer", "active", "enabled"),
        ("static.timer", "active", "static"),
    ];
    let host = native_host("core_ops_unit_file_state", &states, None);
    for (unit, _, _) in states {
        fs::write(host.root.join("systemd").join(unit), format!("{MARKER}{FETCH_TIMER}"))
            .expect("timer");
    }
    let desired = desired_with(
        states
            .iter()
            .map(|(unit, _, _)| timer_workload(unit, FETCH_TIMER))
            .collect(),
    );
    let observed = read_observed_state(&host.quadlets, Some(&desired), None).expect("observed");

    for (unit, _, file_state) in states {
        let observed_unit = observed
            .units
            .iter()
            .find(|observed_unit| observed_unit.unit_name == unit)
            .unwrap_or_else(|| panic!("{unit} observed"));
        assert_eq!(observed_unit.unit_file_state.as_deref(), Some(file_state), "{unit}");
    }
}

/// Plans and applies `desired` against the stubbed host.
fn plan_and_apply(
    host: &SocketHost,
    desired: &core_ops::core::types::DesiredState,
    reload_systemd: bool,
) -> Result<(), core_ops::io::apply::ApplyError> {
    use core_ops::io::apply::apply_plan_with_desired;
    use core_ops::io::observed::read_observed_state;
    let observed = read_observed_state(&host.quadlets, Some(desired), None).expect("observed");
    let plan = core_ops::core::planner::plan(desired, &observed).expect("plan");
    apply_plan_with_desired(&plan, desired, &host.quadlets, reload_systemd).map(|_| ())
}

#[test]
fn live_apply_enables_a_new_timer_between_the_reload_and_its_start() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = crate::integration::source_repo_support::HostGuard::capture();
    let host = native_host("core_ops_enable_new_timer", &[], None);

    let (result, transcript) = live_apply_site_fetch(&host);
    let output = result.unwrap_or_else(|err| panic!("apply failed: {err}\n{transcript}"));
    assert_eq!(output.result.run.summary, "converged", "{transcript}");
    let log = host.mutations();
    let reload = log.iter().position(|l| l == "daemon-reload").expect("reload");
    let enable = log
        .iter()
        .position(|l| l == "reenable site-fetch.timer")
        .unwrap_or_else(|| panic!("{log:?}"));
    let start = log
        .iter()
        .position(|l| l == "start site-fetch.timer")
        .unwrap_or_else(|| panic!("{log:?}"));
    assert!(reload < enable && enable < start, "{log:?}");
}

#[test]
fn apply_disables_a_removed_timer_after_its_stop_and_before_deleting_it() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = native_host("core_ops_disable_removed_timer", &[], None);
    let unit_file = host.root.join("systemd/site-fetch.timer");
    fs::write(&unit_file, format!("{MARKER}{FETCH_TIMER}")).expect("timer");

    plan_and_apply(&host, &desired_with(Vec::new()), true).expect("apply");

    assert_eq!(
        host.mutations(),
        vec!["stop site-fetch.timer", "disable site-fetch.timer", "daemon-reload"]
    );
    let disabled_with_file =
        fs::read_to_string(host.root.join("disabled-with-file")).unwrap_or_default();
    assert_eq!(disabled_with_file, "site-fetch.timer\n");
    assert!(!unit_file.exists());
}

#[test]
fn apply_passes_no_reload_to_reenable() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = native_host("core_ops_enable_no_reload", &[], None);
    let desired = desired_with(vec![timer_workload("site-fetch.timer", FETCH_TIMER)]);

    plan_and_apply(&host, &desired, false).expect("apply");

    assert_eq!(
        host.mutations(),
        vec!["reenable --no-reload site-fetch.timer", "start site-fetch.timer"]
    );
}

#[test]
fn live_apply_reports_a_failed_reenable_on_the_timer_entry() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = crate::integration::source_repo_support::HostGuard::capture();
    let host = native_host(
        "core_ops_enable_fails",
        &[],
        Some("reenable site-fetch.timer"),
    );

    let (result, transcript) = live_apply_site_fetch(&host);

    assert!(result.is_err(), "apply must fail: {transcript}");
    let block_at = transcript
        .find("resource/site-fetch.timer")
        .unwrap_or_else(|| panic!("{transcript}"));
    let block = &transcript[block_at..];
    assert!(block.contains("failed"), "{transcript}");
    assert!(block.contains("Failed to reenable site-fetch.timer."), "{transcript}");
    assert!(
        !host.mutations().contains(&"start site-fetch.timer".to_string()),
        "{:?}",
        host.mutations()
    );
}

/// `systemctl enable` of a unit with `Alias=` links the alias name to the
/// managed file. The link is not another managed unit: observing it would
/// plan its stop, disable and removal on the next apply.
#[test]
fn alias_links_of_enabled_units_are_not_managed_units() {
    use core_ops::io::observed::read_observed_state;
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = native_host("core_ops_enable_alias", &[], None);
    let systemd = host.root.join("systemd");
    let cases = [
        (
            "site-fetch.timer",
            "fetch-alias.timer",
            core_ops::core::types::QuadletType::Timer,
            "[Timer]\nOnBootSec=1h\n\n[Install]\nWantedBy=timers.target\nAlias=fetch-alias.timer\n",
        ),
        (
            "web.socket",
            "web-alias.socket",
            core_ops::core::types::QuadletType::Socket,
            "[Socket]\nListenStream=80\n\n[Install]\nWantedBy=sockets.target\nAlias=web-alias.socket\n",
        ),
        (
            "srv-data.mount",
            "data-alias.mount",
            core_ops::core::types::QuadletType::Mount,
            "[Mount]\nWhat=tmpfs\nWhere=/srv/data\nType=tmpfs\n\n[Install]\nWantedBy=local-fs.target\nAlias=data-alias.mount\n",
        ),
    ];
    let mut workloads = Vec::new();
    for (unit, alias, quadlet_type, contents) in &cases {
        fs::write(systemd.join(unit), format!("{MARKER}{contents}")).expect("unit");
        std::os::unix::fs::symlink(systemd.join(unit), systemd.join(alias)).expect("alias");
        workloads.push(Workload {
            name: unit.rsplit_once('.').map_or(*unit, |(stem, _)| stem).to_string(),
            quadlet_type: quadlet_type.clone(),
            quadlet_contents: format!("{MARKER}{contents}"),
            systemd_unit_name: unit.to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        });
    }
    let desired = desired_with(workloads);

    let observed = read_observed_state(&host.quadlets, Some(&desired), None).expect("observed");
    for (_, alias, _, _) in &cases {
        assert!(
            !observed.workloads.iter().any(|w| w.systemd_unit_name == *alias),
            "{alias} observed as a managed unit"
        );
    }
    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");
    assert!(plan.actions.is_empty(), "{:?}", plan.actions);
}

// ── Native services (quadlet-artifacts) ──

const CLEANUP_SERVICE: &str =
    "[Service]\nType=oneshot\nExecStart=/usr/bin/sh -c 'echo run >> /var/tmp/runs'\n";

fn service_workload(unit: &str, contents: &str) -> Workload {
    Workload {
        name: unit.trim_end_matches(".service").to_string(),
        quadlet_type: core_ops::core::types::QuadletType::Service,
        quadlet_contents: contents.to_string(),
        systemd_unit_name: unit.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

/// quadlet-artifacts/Stale native unit discovery: a marked leftover service is
/// removed, while an unmarked service in the unit directory and a service file
/// in the Quadlet directory are neither observed nor removed.
#[test]
fn stale_native_services_are_discovered_only_by_their_marker() {
    use core_ops::io::observed::read_observed_state;
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = native_host("core_ops_stale_native_service", &[], None);
    let systemd = host.root.join("systemd");
    let leftover = systemd.join("leftover.service");
    let operator = systemd.join("sshd-keygen.service");
    let legacy = host.quadlets.join("legacy.service");
    fs::write(&leftover, format!("{MARKER}{CLEANUP_SERVICE}")).expect("leftover");
    fs::write(&operator, CLEANUP_SERVICE).expect("operator service");
    fs::write(&legacy, CLEANUP_SERVICE).expect("legacy service");
    let desired = desired_with(Vec::new());

    let observed = read_observed_state(&host.quadlets, Some(&desired), None).expect("observed");
    let names: Vec<&str> = observed
        .workloads
        .iter()
        .map(|w| w.systemd_unit_name.as_str())
        .collect();
    assert_eq!(names, vec!["leftover.service"]);

    plan_and_apply(&host, &desired, true).expect("apply");
    assert_eq!(
        host.mutations(),
        vec!["stop leftover.service", "disable leftover.service", "daemon-reload"]
    );
    assert!(!leftover.exists());
    assert!(operator.exists());
    assert!(legacy.exists());
}

/// quadlet-artifacts/Native unit placement: a native service is written to the
/// systemd unit directory, and its removal deletes exactly the unit file,
/// leaving operator drop-ins in place. The same holds for a timer.
#[test]
fn native_unit_removal_keeps_operator_drop_ins() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = native_host("core_ops_native_service_dropins", &[], None);
    let systemd = host.root.join("systemd");
    let desired = desired_with(vec![
        service_workload("cleanup.service", &format!("{MARKER}{CLEANUP_SERVICE}")),
        timer_workload("cleanup.timer", &format!("{MARKER}{FETCH_TIMER}")),
    ]);

    plan_and_apply(&host, &desired, true).expect("create");
    let service_file = systemd.join("cleanup.service");
    let timer_file = systemd.join("cleanup.timer");
    assert_eq!(
        fs::read_to_string(&service_file).expect("service written"),
        format!("{MARKER}{CLEANUP_SERVICE}")
    );
    assert!(timer_file.is_file());
    assert!(!host.quadlets.join("cleanup.service").exists());

    let mut drop_ins = Vec::new();
    for unit in ["cleanup.service", "cleanup.timer"] {
        let dir = systemd.join(format!("{unit}.d"));
        fs::create_dir_all(&dir).expect("drop-in dir");
        fs::write(dir.join("10-local.conf"), "[Unit]\nDescription=local\n").expect("drop-in");
        drop_ins.push(dir.join("10-local.conf"));
    }

    plan_and_apply(&host, &desired_with(Vec::new()), true).expect("remove");
    assert!(!service_file.exists());
    assert!(!timer_file.exists());
    for drop_in in drop_ins {
        assert!(drop_in.is_file(), "{} kept", drop_in.display());
    }
}
