use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::integration::env_lock::path_lock;
use crate::integration::source_repo_support::HostGuard;
use core_ops::cli::plan as plan_cmd;
use core_ops::cli::report::{build_plan_output, inspect_plan_dependencies};
use core_ops::core::errors::CoreError;
use core_ops::core::evaluate::build_desired_snapshot_from_state;
use core_ops::core::planner::direct_and_transitive_prerequisite_refs;
use core_ops::core::reconcile::reconcile_deterministic_plan;
use core_ops::core::reconcile::{reconcile_plan, ReconcileDependencies};
use core_ops::core::types::{
    Boundaries, BoundaryScope, DeterministicPersistedState, DriftCategory, EnabledState, Invariant,
    ManagedObjectKind, NormalizedManagedObject, NormalizedSnapshot, ObservedUnit, QuadletType,
    RestartPolicy, RetainedAppliedSnapshot, UnitActiveState, Workload,
};
use core_ops::io::apply::apply_plan;
use core_ops::io::observed::{build_observed_snapshot, read_observed_state};
use core_ops::io::repo::{load_desired_state, HOST_OVERRIDE_ENV};
use core_ops::io::state::{
    persist_never_run_state, persist_success_state, write_deterministic_state,
    write_persisted_state, STATE_FILE_ENV,
};

fn temp_dir(prefix: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    path.push(format!("{}_{}", prefix, nanos));
    path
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

/// Builds services/alpha/quadlet/alpha.container plus
/// hosts/<host>/host.yaml under the formalized layout, commits the
/// tree, and returns the resulting commit SHA.
fn init_git_repo(repo: &std::path::Path, host: &str) -> String {
    fs::create_dir_all(repo).expect("create repo dir");
    let services = repo.join("services/alpha/quadlet");
    let hosts = repo.join(format!("hosts/{host}"));
    fs::create_dir_all(&services).expect("services");
    fs::create_dir_all(&hosts).expect("hosts");
    fs::write(
        services.join("alpha.container"),
        "[Container]\nImage=alpine\n",
    )
    .expect("write quadlet");
    fs::write(
        hosts.join("host.yaml"),
        format!("host: {host}\nservices:\n  - alpha\n"),
    )
    .expect("write host.yaml");
    crate::integration::source_repo_support::git_init_commit(repo)
}

#[test]
fn plan_does_not_apply_changes() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = temp_dir("core_ops_repo_plan");
    let rev = init_git_repo(&repo, "example-host");

    let host_quadlets = temp_dir("core_ops_host_plan").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("create host quadlets");

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, false)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    let result = reconcile_plan(&deps).expect("plan");

    assert_eq!(result.run.summary, "planned");
    assert!(!result.plan.actions.is_empty());
    assert!(std::fs::read_dir(&host_quadlets).unwrap().next().is_none());
}

#[test]
fn cli_plan_summary_uses_deterministic_reconciliation_view() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = temp_dir("core_ops_repo_plan_summary");
    let rev = init_git_repo(&repo, "example-host");

    let host_quadlets = temp_dir("core_ops_host_plan_summary").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("create host quadlets");

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, false)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    let output = plan_cmd::plan(&deps, false).expect("cli plan output");
    let summary = strip_ansi(&output.summary);

    assert!(summary.contains("Plan for host "));
    assert!(summary.contains(" @ "));
    assert!(!summary.contains("scope:default"));
    assert!(summary.contains("Summary"));
    assert!(!summary.contains("\n    metadata\n"));
}

#[test]
fn cli_plan_distinguishes_first_run_and_recovery_headers() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let state_dir = temp_dir("core_ops_state_plan_first_run");
    fs::create_dir_all(&state_dir).expect("create state dir");
    let state_file = state_dir.join("status.json");
    let _state_guard = EnvGuard {
        key: STATE_FILE_ENV.to_string(),
        previous: std::env::var_os(STATE_FILE_ENV),
    };
    std::env::set_var(STATE_FILE_ENV, &state_file);
    let repo = temp_dir("core_ops_repo_plan_first_run");
    let rev = init_git_repo(&repo, "example-host");

    let first_run_quadlets = temp_dir("core_ops_host_plan_first_run").join("core-ops");
    fs::create_dir_all(&first_run_quadlets).expect("create host quadlets");
    let first_deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&first_run_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &first_run_quadlets, false)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };
    let first_output = plan_cmd::plan(&first_deps, false).expect("first run plan output");
    let first_summary = strip_ansi(&first_output.summary);
    assert!(first_summary.contains("(first run)"));

    let recovery_quadlets = temp_dir("core_ops_host_plan_recovery").join("core-ops");
    fs::create_dir_all(&recovery_quadlets).expect("create recovery quadlets");
    fs::write(
        recovery_quadlets.join("alpha.container"),
        "[Container]\nImage=alpine:stale\n",
    )
    .expect("write residual quadlet");
    let recovery_deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&recovery_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &recovery_quadlets, false)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };
    let recovery_output = plan_cmd::plan(&recovery_deps, false).expect("recovery plan output");
    let recovery_summary = strip_ansi(&recovery_output.summary);
    assert!(recovery_summary.contains("(recovery from failed initial apply)"));
}

#[test]
fn cli_plan_exposes_machine_readable_plan_output() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = temp_dir("core_ops_repo_plan_machine");
    let rev = init_git_repo(&repo, "example-host");

    let host_quadlets = temp_dir("core_ops_host_plan_machine").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("create host quadlets");

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, false)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    let output = plan_cmd::plan(&deps, false).expect("cli plan output");
    let parsed: serde_json::Value =
        serde_json::from_str(&output.machine).expect("parse machine plan");

    assert_eq!(parsed["view_kind"].as_str(), Some("plan"));
    assert!(parsed["entries"].is_array());
    assert_eq!(
        parsed["revision_context"]["target_revision"].as_str(),
        Some(rev.as_str())
    );
}

#[test]
fn cli_plan_json_stdout_remains_machine_parseable_with_audit_dir() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let repo = temp_dir("core_ops_repo_plan_json_audit");
    let rev = init_git_repo(&repo, "example-host");

    let host_quadlets = temp_dir("core_ops_host_plan_json_audit").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("create host quadlets");

    let audit_dir = temp_dir("core_ops_plan_audit_dir");
    fs::create_dir_all(&audit_dir).expect("create audit dir");

    let state_file = temp_dir("core_ops_plan_json_audit_state.json");
    persist_never_run_state(&state_file, repo.to_str().expect("repo path"), &rev)
        .expect("write init state");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_core-ops"))
        .arg("plan")
        .arg("--quadlet-dir")
        .arg(host_quadlets.to_str().expect("quadlet dir"))
        .arg("--audit-dir")
        .arg(audit_dir.to_str().expect("audit dir"))
        .arg("--json")
        .env(STATE_FILE_ENV, &state_file)
        .env(HOST_OVERRIDE_ENV, "example-host")
        .output()
        .expect("run core-ops plan");

    assert!(output.status.success(), "plan failed: {:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value = serde_json::from_str(stdout.trim()).expect("parse stdout json");

    assert_eq!(parsed["view_kind"].as_str(), Some("plan"));
    assert!(!stdout.contains("\naudit "));
}

#[test]
fn cli_plan_uses_host_override_for_scope_when_observed_host_info_is_absent() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let previous = std::env::var_os("CORE_OPS_HOST");
    std::env::set_var("CORE_OPS_HOST", "kadath");
    let _guard = EnvGuard {
        key: "CORE_OPS_HOST".to_string(),
        previous,
    };

    let repo = temp_dir("core_ops_repo_plan_host_scope");
    let rev = init_git_repo(&repo, "kadath");

    let host_quadlets = temp_dir("core_ops_host_plan_host_scope").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("create host quadlets");

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, false)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    let output = plan_cmd::plan(&deps, false).expect("cli plan output");
    let summary = strip_ansi(&output.summary);

    assert!(summary.contains("Plan for host kadath @ "));
}

#[test]
fn cli_plan_header_uses_persisted_last_applied_revision_when_available() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = temp_dir("core_ops_repo_plan_previous_revision");
    let rev = init_git_repo(&repo, "example-host");

    let host_quadlets = temp_dir("core_ops_host_plan_previous_revision").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("create host quadlets");

    let state_dir = temp_dir("core_ops_state_plan_previous_revision");
    fs::create_dir_all(&state_dir).expect("create state dir");
    let state_file = state_dir.join("status.json");
    persist_success_state(&state_file, repo.to_str().unwrap(), "main", "a1b2c3d")
        .expect("persist state");
    let _guard = EnvGuard {
        key: STATE_FILE_ENV.to_string(),
        previous: std::env::var_os(STATE_FILE_ENV),
    };
    std::env::set_var(STATE_FILE_ENV, &state_file);

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, false)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    let output = plan_cmd::plan(&deps, false).expect("cli plan output");
    let summary = strip_ansi(&output.summary);

    assert!(summary.contains("Plan for host "));
    assert!(summary.contains("a1b2c3d → "));
}

#[test]
fn cli_plan_fails_when_persisted_state_is_unreadable() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = temp_dir("core_ops_repo_plan_unreadable_state");
    let rev = init_git_repo(&repo, "example-host");

    let host_quadlets = temp_dir("core_ops_host_plan_unreadable_state").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("create host quadlets");

    let state_dir = temp_dir("core_ops_state_plan_unreadable_state");
    fs::create_dir_all(&state_dir).expect("create state dir");
    let _guard = EnvGuard {
        key: STATE_FILE_ENV.to_string(),
        previous: std::env::var_os(STATE_FILE_ENV),
    };
    std::env::set_var(STATE_FILE_ENV, &state_dir);

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, false)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    let err = match plan_cmd::plan(&deps, false) {
        Ok(_) => panic!("plan should fail on unreadable state path"),
        Err(err) => err,
    };
    assert!(err.message.contains("failed to read persisted state"));
    assert!(err.message.contains(&state_dir.display().to_string()));
}

#[test]
fn desired_snapshot_extracts_config_and_runtime_dependency_refs() {
    let desired = core_ops::core::types::DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev-1".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![
            Workload {
                name: "/etc/app.env".to_string(),
                quadlet_type: QuadletType::ConfigFile,
                quadlet_contents: "A=B".to_string(),
                systemd_unit_name: "/etc/app.env".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
            Workload {
                name: "app-data".to_string(),
                quadlet_type: QuadletType::Volume,
                quadlet_contents: "[Volume]\nVolumeName=app-data\n".to_string(),
                systemd_unit_name: "app-data.volume".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
            Workload {
                name: "app".to_string(),
                quadlet_type: QuadletType::Network,
                quadlet_contents: "[Network]\nNetworkName=app\n".to_string(),
                systemd_unit_name: "app.network".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
            Workload {
                name: "app-http".to_string(),
                quadlet_type: QuadletType::Socket,
                quadlet_contents: "[Socket]\nListenStream=8080\n".to_string(),
                systemd_unit_name: "app-http.socket".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
            Workload {
                name: "app".to_string(),
                quadlet_type: QuadletType::Container,
                quadlet_contents: "[Container]\nEnvironmentFile=/etc/app.env\nVolume=app-data.volume:/var/lib/app\nNetwork=app\n\n[Service]\nSockets=app-http.socket\n".to_string(),
                systemd_unit_name: "app.container".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
        ],
        mount_declarations: Vec::new(),
        mount_dependencies: Vec::new(),
        managed_config_paths: vec!["/etc/app.env".to_string()],
        managed_config_roots: vec!["/etc".to_string()],
        invariants: Vec::new(),
        boundaries: Boundaries { scopes: Vec::new() },
    };

    let snapshot = build_desired_snapshot_from_state(&desired, "host:alpha");
    let container = snapshot
        .objects
        .iter()
        .find(|object| object.object_id == "app.container")
        .expect("container object");

    assert_eq!(
        container.dependency_refs,
        vec![
            "/etc/app.env".to_string(),
            "app-data.volume".to_string(),
            "app-http.socket".to_string(),
            "app.network".to_string(),
        ]
    );
}

#[test]
fn observed_snapshot_matches_desired_snapshot_when_contents_match() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = temp_dir("core_ops_repo_snapshot_match");
    let rev = init_git_repo(&repo, "example-host");
    let desired = load_desired_state(repo.to_str().unwrap(), &rev).expect("desired state");

    let host_quadlets = temp_dir("core_ops_host_snapshot_match").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("create host quadlets");
    for workload in &desired.workloads {
        fs::write(
            host_quadlets.join(&workload.systemd_unit_name),
            &workload.quadlet_contents,
        )
        .expect("write observed workload");
    }

    let observed = read_observed_state(&host_quadlets, Some(&desired), Some("obs".to_string()))
        .expect("observed state");
    let desired_snapshot = build_desired_snapshot_from_state(&desired, "host:alpha");
    let observed_snapshot = build_observed_snapshot(&observed, Some(&desired), "host:alpha");

    assert_eq!(desired_snapshot.objects, observed_snapshot.objects);
}

struct EnvGuard {
    key: String,
    previous: Option<std::ffi::OsString>,
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        if let Some(value) = &self.previous {
            std::env::set_var(&self.key, value);
        } else {
            std::env::remove_var(&self.key);
        }
    }
}

fn map_io_error<E: std::fmt::Display>(err: E) -> CoreError {
    CoreError::new(core_ops::core::types::FailureClass::Plan, err.to_string())
}

fn object(
    object_id: &str,
    object_kind: ManagedObjectKind,
    material_fields: &[(&str, &str)],
    dependency_refs: &[&str],
) -> NormalizedManagedObject {
    NormalizedManagedObject {
        object_id: object_id.to_string(),
        object_kind,
        material_fields: material_fields
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        dependency_refs: dependency_refs
            .iter()
            .map(|value| value.to_string())
            .collect(),
    }
}

#[test]
fn external_drift_is_classified_and_ordering_is_dependency_aware() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            object(
                "config:/etc/alpha/env",
                ManagedObjectKind::RenderedArtifact,
                &[("path", "/etc/alpha/env"), ("sha", "abc123")],
                &[],
            ),
            object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service"), ("image", "ghcr.io/example:1")],
                &["config:/etc/alpha/env"],
            ),
        ],
    };
    let last_applied = desired.clone();
    let actual = NormalizedSnapshot {
        revision_id: Some("obs-1".to_string()),
        scope_id: desired.scope_id.clone(),
        objects: vec![
            object(
                "config:/etc/alpha/env",
                ManagedObjectKind::RenderedArtifact,
                &[("path", "/etc/alpha/env"), ("sha", "abc123")],
                &[],
            ),
            object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[
                    ("unit", "alpha.service"),
                    ("image", "ghcr.io/example:debug"),
                ],
                &["config:/etc/alpha/env"],
            ),
        ],
    };

    let result = reconcile_deterministic_plan(&desired, Some(&last_applied), &actual)
        .expect("deterministic plan");

    assert_eq!(result.plan.actions[0].object_id, "config:/etc/alpha/env");
    assert_eq!(result.plan.actions[1].object_id, "alpha.service");
    assert_eq!(result.plan.drift_records.len(), 1);
    assert_eq!(
        result.plan.drift_records[0].category,
        DriftCategory::ExternalDrift
    );
    assert!(result.plan.actions[1]
        .semantic_diff
        .get("image")
        .expect("image diff")
        .contains("ghcr.io/example:debug"));
}

#[test]
fn dependency_inspection_exposes_prerequisites_dependents_blockers_and_transitive_context() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-3".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            object(
                "config:/etc/alpha/base",
                ManagedObjectKind::RenderedArtifact,
                &[("path", "/etc/alpha/base")],
                &[],
            ),
            object(
                "config:/etc/alpha/env",
                ManagedObjectKind::RenderedArtifact,
                &[("path", "/etc/alpha/env"), ("sha", "abc123")],
                &["config:/etc/alpha/base"],
            ),
            object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service"), ("image", "ghcr.io/example:1")],
                &["config:/etc/alpha/env", "missing.mount"],
            ),
            object(
                "alpha.timer",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.timer")],
                &["alpha.service"],
            ),
        ],
    };
    let actual = desired.clone();
    let result = reconcile_deterministic_plan(&desired, Some(&desired), &actual)
        .expect("deterministic plan");

    let inspected = inspect_plan_dependencies(&result.plan, "alpha.service");
    let (direct, transitive) =
        direct_and_transitive_prerequisite_refs(&result.plan.graph, "alpha.service");

    let labels = inspected
        .iter()
        .map(|edge| format!("{:?}:{}", edge.relation, edge.object.display_id))
        .collect::<Vec<_>>();
    assert_eq!(direct[0].display_id, "config/etc/alpha/env");
    assert_eq!(transitive[0].display_id, "config/etc/alpha/base");
    assert!(labels.contains(&"Prerequisite:config/etc/alpha/env".to_string()));
    assert!(labels.contains(&"Dependent:service/alpha.timer".to_string()));
    assert!(labels.contains(&"Blocker:mount/missing.mount".to_string()));

    let blocked = result
        .plan
        .actions
        .iter()
        .find(|action| action.object_id == "alpha.service")
        .expect("alpha.service action");
    assert!(blocked
        .dependency_context
        .contains(&"missing.mount".to_string()));
}

#[test]
fn machine_plan_output_retains_dependencies_when_default_human_plan_collapses_unchanged_trees() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            object(
                "config:/etc/alpha/env",
                ManagedObjectKind::RenderedArtifact,
                &[("path", "/etc/alpha/env"), ("sha", "abc123")],
                &[],
            ),
            object(
                "alpha.network",
                ManagedObjectKind::QuadletResource,
                &[("unit", "alpha-network.service")],
                &[],
            ),
            object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service")],
                &["config:/etc/alpha/env", "alpha.network"],
            ),
        ],
    };
    let result = reconcile_deterministic_plan(&desired, Some(&desired), &desired)
        .expect("deterministic plan");
    let rendered = strip_ansi(
        &core_ops::cli::report::format_deterministic_plan_report_with_options(&result.plan, false),
    );
    let machine = build_plan_output(&result.plan);

    assert!(!rendered.contains("requires"));
    let service_entry = machine
        .entries
        .iter()
        .find(|entry| entry.object.display_id == "service/alpha.service")
        .expect("service entry");
    assert_eq!(service_entry.dependencies.len(), 2);
}

#[test]
fn cli_plan_uses_retained_snapshot_baseline_for_expected_deletions() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let state_dir = temp_dir("core_ops_plan_retained_snapshot");
    fs::create_dir_all(&state_dir).expect("create state dir");
    let state_file = state_dir.join("status.json");
    let deterministic_file = state_dir.join("deterministic-state.json");
    std::env::set_var(STATE_FILE_ENV, &state_file);
    struct EnvGuard;
    impl Drop for EnvGuard {
        fn drop(&mut self) {
            std::env::remove_var(STATE_FILE_ENV);
        }
    }
    let _guard = EnvGuard;

    persist_success_state(&state_file, "repo", "rev-1", "obs").expect("persist success state");
    let observed_workload = Workload {
        name: "whoami".to_string(),
        quadlet_type: QuadletType::Container,
        quadlet_contents: "[Container]\nImage=docker.io/traefik/whoami:v1\n".to_string(),
        systemd_unit_name: "whoami.container".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    let observed_state = core_ops::core::types::ObservedState {
        observed_revision_id: Some("obs".to_string()),
        units: Vec::new(),
        workloads: vec![observed_workload.clone()],
        template_instances: Default::default(),
        last_reconcile_id: None,
        host_info: Some(core_ops::core::types::HostInfo {
            hostname: "alpha".to_string(),
            os_id: "fedora-coreos".to_string(),
        }),
        foreign: Default::default(),
    };
    let actual = build_observed_snapshot(&observed_state, None, "host:alpha");
    let retained_snapshot = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: actual.scope_id.clone(),
        objects: actual.objects.clone(),
    };
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![],
    };
    write_deterministic_state(
        &deterministic_file,
        &DeterministicPersistedState {
            schema_version: 1,
            current_scope: "host:alpha".to_string(),
            latest_convergence: None,
            latest_rollback_target: None,
            retained_snapshots: vec![RetainedAppliedSnapshot {
                revision_id: "rev-1".to_string(),
                scope_id: "host:alpha".to_string(),
                requested_repository: None,
                requested_ref: None,
                snapshot: retained_snapshot.clone(),
                retained: true,
            }],
        },
    )
    .expect("write deterministic state");
    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| {
            Ok(core_ops::core::types::DesiredState {
                repository_ref: "repo".to_string(),
                revision_id: "rev-2".to_string(),
                requested_repository: None,
                requested_ref: None,
                workloads: Vec::new(),
                mount_declarations: Vec::new(),
                mount_dependencies: Vec::new(),
                managed_config_paths: Vec::new(),
                managed_config_roots: Vec::new(),
                invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
                boundaries: Boundaries {
                    scopes: vec![BoundaryScope::QuadletSystemd],
                },
            })
        },
        read_observed: &|_| Ok(observed_state.clone()),
        apply_plan: &|_, _| Ok(()),
    };

    let result = reconcile_deterministic_plan(&desired, Some(&retained_snapshot), &actual)
        .expect("sanity deterministic plan");
    assert_eq!(
        result.plan.drift_records[0].category,
        DriftCategory::ExpectedChange
    );

    let output = plan_cmd::plan(&deps, false).expect("cli plan output");
    let summary = strip_ansi(&output.summary);

    assert!(summary.contains("Plan for host alpha @ rev-1 → rev-2"));
    assert!(!summary.contains("(with drift)"));
}

// ── US1 tests: config-file changes trigger dependent container restarts ──────

fn config_desired_state(
    workloads: Vec<Workload>,
    config_paths: Vec<String>,
) -> core_ops::core::types::DesiredState {
    core_ops::core::types::DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads,
        mount_declarations: Vec::new(),
        mount_dependencies: Vec::new(),
        managed_config_paths: config_paths,
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: core_ops::core::types::Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    }
}

fn config_observed_state(workloads: Vec<Workload>) -> core_ops::core::types::ObservedState {
    core_ops::core::types::ObservedState {
        observed_revision_id: Some("obs".to_string()),
        units: Vec::new(),
        workloads,
        template_instances: Default::default(),
        last_reconcile_id: None,
        host_info: None,
        foreign: Default::default(),
    }
}

fn config_observed_state_with_units(
    workloads: Vec<Workload>,
    units: Vec<ObservedUnit>,
) -> core_ops::core::types::ObservedState {
    core_ops::core::types::ObservedState {
        observed_revision_id: Some("obs".to_string()),
        units,
        workloads,
        template_instances: Default::default(),
        last_reconcile_id: None,
        host_info: None,
        foreign: Default::default(),
    }
}

fn active_unit(unit_name: &str) -> ObservedUnit {
    ObservedUnit {
        unit_name: unit_name.to_string(),
        active_state: UnitActiveState::Active,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }
}

fn inactive_unit(unit_name: &str) -> ObservedUnit {
    ObservedUnit {
        unit_name: unit_name.to_string(),
        active_state: UnitActiveState::Inactive,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }
}

fn config_file_workload(path: &str, contents: &str) -> Workload {
    Workload {
        name: path.to_string(),
        quadlet_type: QuadletType::ConfigFile,
        quadlet_contents: contents.to_string(),
        systemd_unit_name: path.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

fn container_workload_with_env_file(name: &str, env_file_path: &str) -> Workload {
    Workload {
        name: name.to_string(),
        quadlet_type: QuadletType::Container,
        quadlet_contents: format!(
            "[Container]\nImage=docker.io/example/app:latest\nEnvironmentFile={env_file_path}\n"
        ),
        systemd_unit_name: format!("{name}.container"),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

#[test]
fn config_file_change_schedules_restart_for_dependent_container() {
    let config_path = "/etc/runner/env";
    let desired = config_desired_state(
        vec![
            config_file_workload(config_path, "KEY=new_value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![config_path.to_string()],
    );
    // Container is active (running) — restart must be scheduled.
    // ObservedUnit names are runtime names (app.service), not quadlet names (app.container).
    let observed = config_observed_state_with_units(
        vec![
            config_file_workload(config_path, "KEY=old_value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![active_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    let action_types: Vec<_> = plan
        .actions
        .iter()
        .map(|a| (&a.action_type, a.target.as_str()))
        .collect();

    let restart_pos = plan
        .actions
        .iter()
        .position(|a| {
            a.action_type == core_ops::core::types::PlanActionType::RestartUnit
                && a.target == "app.service"
        })
        .unwrap_or_else(|| panic!("expected RestartUnit for app.service, got: {action_types:?}"));

    let write_pos = plan
        .actions
        .iter()
        .position(|a| {
            a.action_type == core_ops::core::types::PlanActionType::WriteQuadlet
                && a.target == config_path
        })
        .expect("expected WriteQuadlet for config file");

    assert!(
        write_pos < restart_pos,
        "WriteQuadlet must precede RestartUnit"
    );
}

#[test]
fn config_file_change_no_restart_when_no_dependents() {
    let config_path = "/etc/runner/env";
    let desired = config_desired_state(
        vec![config_file_workload(config_path, "KEY=new_value")],
        vec![config_path.to_string()],
    );
    let observed = config_observed_state(vec![config_file_workload(config_path, "KEY=old_value")]);

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    let restart_actions: Vec<_> = plan
        .actions
        .iter()
        .filter(|a| a.action_type == core_ops::core::types::PlanActionType::RestartUnit)
        .collect();

    assert!(
        restart_actions.is_empty(),
        "expected no RestartUnit actions when no dependent containers, got: {restart_actions:?}"
    );
}

#[test]
fn config_file_remove_schedules_restart_for_dependent_container() {
    let config_path = "/etc/runner/env";
    // Desired: container only (config file removed)
    let desired = config_desired_state(
        vec![container_workload_with_env_file("app", config_path)],
        vec![], // config removed from desired, so not in managed_config_paths
    );
    // Observed: both config file and container present; container is active (running).
    // ObservedUnit names are runtime names (app.service), not quadlet names (app.container).
    let observed = config_observed_state_with_units(
        vec![
            config_file_workload(config_path, "KEY=old_value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![active_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    assert!(
        plan.actions.iter().any(|a| {
            a.action_type == core_ops::core::types::PlanActionType::RestartUnit
                && a.target == "app.service"
        }),
        "expected RestartUnit for app.service when config file is removed"
    );
}

#[test]
fn config_file_change_no_duplicate_restart_when_container_also_changed() {
    let config_path = "/etc/runner/env";
    let desired = config_desired_state(
        vec![
            config_file_workload(config_path, "KEY=new_value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![config_path.to_string()],
    );
    // Container also changed independently (different quadlet_contents); container is active.
    // ObservedUnit names are runtime names (app.service), not quadlet names (app.container).
    let observed = config_observed_state_with_units(
        vec![
            config_file_workload(config_path, "KEY=old_value"),
            Workload {
                name: "app".to_string(),
                quadlet_type: QuadletType::Container,
                quadlet_contents: format!(
                    "[Container]\nImage=docker.io/example/app:v1\nEnvironmentFile={config_path}\n"
                ),
                systemd_unit_name: "app.container".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
        ],
        vec![active_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    // actions_for_diff emits RestartUnit("app.container") for the container change;
    // the config-change pass must not add a second RestartUnit for the same workload
    // (regardless of which name — quadlet or runtime — is used for the target).
    let restart_count = plan
        .actions
        .iter()
        .filter(|a| {
            a.action_type == core_ops::core::types::PlanActionType::RestartUnit
                && (a.target == "app.service" || a.target == "app.container")
        })
        .count();

    assert_eq!(
        restart_count, 1,
        "expected exactly one RestartUnit for app (any form), got {restart_count}"
    );
}

// ── US2 tests: apply report reflects actual restart execution ────────────────

#[test]
fn config_file_change_report_shows_restarted_when_restart_executed() {
    use core_ops::cli::report::build_apply_output;
    use core_ops::core::types::{
        ConvergenceStatus, DeterministicActionClass, DeterministicConvergenceRecord,
        DeterministicPlannedAction, DeterministicReconciliationPlan, ExecutionState,
        SemanticDependencyGraph,
    };
    use std::collections::BTreeMap;

    let plan = DeterministicReconciliationPlan {
        desired_revision_id: Some("rev".to_string()),
        baseline_revision_id: Some("base".to_string()),
        requested_repository: None,
        requested_ref: None,
        last_applied_requested_repository: None,
        last_applied_requested_ref: None,
        scope_id: "host:test".to_string(),
        actions: vec![DeterministicPlannedAction {
            template_instances: Vec::new(),
            activated_service: None,
            object_id: "app.container".to_string(),
            classification: DeterministicActionClass::Restart,
            reason: "config file changed".to_string(),
            dependency_context: Vec::new(),
            semantic_diff: BTreeMap::new(),
            notes: Vec::new(),
        }],
        drift_records: Vec::new(),
        graph: SemanticDependencyGraph {
            nodes: Vec::new(),
            edges: Vec::new(),
        },
    };

    let convergence = DeterministicConvergenceRecord {
        desired_revision_id: "rev".to_string(),
        scope_id: "host:test".to_string(),
        status: ConvergenceStatus::Success,
        attempt_count: 1,
        affected_objects: vec!["app.container".to_string()],
        completed_actions: vec!["app.container".to_string()],
        failed_actions: Vec::new(),
        can_continue: true,
    };

    let output = build_apply_output(&plan, &[], Some(&convergence));

    let terminal = output
        .events
        .iter()
        .find(|e| {
            e.object.name == "app.container"
                && e.event_kind
                    == core_ops::core::types::ExecutionEventKind::ObjectTerminal
        })
        .expect("terminal event for app.container");

    assert_eq!(
        terminal.state,
        ExecutionState::Restarted,
        "expected Restarted state when restart succeeded"
    );
}

#[test]
fn config_file_change_report_shows_failed_when_restart_fails() {
    use core_ops::cli::report::build_apply_output;
    use core_ops::core::types::{
        ConvergenceStatus, DeterministicActionClass, DeterministicConvergenceRecord,
        DeterministicPlannedAction, DeterministicReconciliationPlan, ExecutionState,
        SemanticDependencyGraph,
    };
    use std::collections::BTreeMap;

    let plan = DeterministicReconciliationPlan {
        desired_revision_id: Some("rev".to_string()),
        baseline_revision_id: Some("base".to_string()),
        requested_repository: None,
        requested_ref: None,
        last_applied_requested_repository: None,
        last_applied_requested_ref: None,
        scope_id: "host:test".to_string(),
        actions: vec![DeterministicPlannedAction {
            template_instances: Vec::new(),
            activated_service: None,
            object_id: "app.container".to_string(),
            classification: DeterministicActionClass::Restart,
            reason: "config file changed".to_string(),
            dependency_context: Vec::new(),
            semantic_diff: BTreeMap::new(),
            notes: Vec::new(),
        }],
        drift_records: Vec::new(),
        graph: SemanticDependencyGraph {
            nodes: Vec::new(),
            edges: Vec::new(),
        },
    };

    let convergence = DeterministicConvergenceRecord {
        desired_revision_id: "rev".to_string(),
        scope_id: "host:test".to_string(),
        status: ConvergenceStatus::Failed,
        attempt_count: 1,
        affected_objects: vec!["app.container".to_string()],
        completed_actions: Vec::new(),
        failed_actions: vec!["app.container".to_string()],
        can_continue: false,
    };

    let output = build_apply_output(&plan, &[], Some(&convergence));

    let terminal = output
        .events
        .iter()
        .find(|e| {
            e.object.name == "app.container"
                && e.event_kind
                    == core_ops::core::types::ExecutionEventKind::ObjectTerminal
        })
        .expect("terminal event for app.container");

    assert_eq!(
        terminal.state,
        ExecutionState::Failed,
        "expected Failed state when restart fails, got {:?}",
        terminal.state
    );
}

// ── US3 tests: Add-case edge cases ───────────────────────────────────────────

#[test]
fn config_file_add_restarts_already_running_container() {
    let config_path = "/etc/runner/env";
    // Desired: config file (new) + container with dependency
    let desired = config_desired_state(
        vec![
            config_file_workload(config_path, "KEY=value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![config_path.to_string()],
    );
    // Observed: container PRESENT and ACTIVE but config file ABSENT.
    // ObservedUnit names are runtime names (app.service), not quadlet names (app.container).
    let observed = config_observed_state_with_units(
        vec![container_workload_with_env_file("app", config_path)],
        vec![active_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    assert!(
        plan.actions.iter().any(|a| {
            a.action_type == core_ops::core::types::PlanActionType::RestartUnit
                && a.target == "app.service"
        }),
        "expected RestartUnit for already-running (active) container when config file is added"
    );
}

#[test]
fn config_file_add_no_restart_for_stopped_container() {
    let config_path = "/etc/runner/env";
    // Desired: config file (new) + container with dependency
    let desired = config_desired_state(
        vec![
            config_file_workload(config_path, "KEY=value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![config_path.to_string()],
    );
    // Observed: container PRESENT but INACTIVE — intentionally stopped.
    // ObservedUnit names are runtime names (app.service), not quadlet names (app.container).
    let observed = config_observed_state_with_units(
        vec![container_workload_with_env_file("app", config_path)],
        vec![inactive_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    assert!(
        !plan.actions.iter().any(|a| {
            a.action_type == core_ops::core::types::PlanActionType::RestartUnit
                && a.target == "app.service"
        }),
        "expected NO RestartUnit for stopped (inactive) container when config file is added"
    );
}

#[test]
fn config_file_remove_schedules_restart_via_volume_dependency() {
    let config_path = "/etc/app/config";
    // Container depends on config via Volume= mount (not EnvironmentFile=)
    let container_with_volume = Workload {
        name: "app".to_string(),
        quadlet_type: QuadletType::Container,
        quadlet_contents: format!(
            "[Container]\nImage=docker.io/example/app:latest\nVolume={config_path}:/cfg:Z\n"
        ),
        systemd_unit_name: "app.container".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    // Desired: container only (config file removed)
    let desired = config_desired_state(
        vec![container_with_volume.clone()],
        vec![], // config removed from desired, so not in managed_config_paths
    );
    // Observed: both config file and container present; container is active (running).
    // ObservedUnit names are runtime names (app.service), not quadlet names (app.container).
    let observed = config_observed_state_with_units(
        vec![
            config_file_workload(config_path, "option=value"),
            container_with_volume,
        ],
        vec![active_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    assert!(
        plan.actions.iter().any(|a| {
            a.action_type == core_ops::core::types::PlanActionType::RestartUnit
                && a.target == "app.service"
        }),
        "expected RestartUnit for container with Volume= dependency when config file is removed"
    );
}

#[test]
fn config_file_change_no_duplicate_restart_when_container_changed_via_socket_activation() {
    let config_path = "/etc/runner/env";
    // Socket-activated container: app.socket + app.container both in desired.
    // When app.container changes, actions_for_diff emits RestartUnit(app.service)
    // (runtime name), not RestartUnit(app.container). The config-change pass must
    // normalize to the same key and not add a second restart.
    let socket_workload = Workload {
        name: "app".to_string(),
        quadlet_type: QuadletType::Socket,
        quadlet_contents: "[Socket]\nListenStream=8080\n".to_string(),
        systemd_unit_name: "app.socket".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    let desired = config_desired_state(
        vec![
            config_file_workload(config_path, "KEY=new_value"),
            container_workload_with_env_file("app", config_path),
            socket_workload.clone(),
        ],
        vec![config_path.to_string()],
    );
    let observed = config_observed_state_with_units(
        vec![
            config_file_workload(config_path, "KEY=old_value"),
            // Container has old image — triggers a Change diff and RestartUnit(app.service)
            Workload {
                name: "app".to_string(),
                quadlet_type: QuadletType::Container,
                quadlet_contents: format!(
                    "[Container]\nImage=docker.io/example/app:v1\nEnvironmentFile={config_path}\n"
                ),
                systemd_unit_name: "app.container".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
            socket_workload,
        ],
        vec![active_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    let restart_count = plan
        .actions
        .iter()
        .filter(|a| a.action_type == core_ops::core::types::PlanActionType::RestartUnit)
        .filter(|a| a.target == "app.service" || a.target == "app.container")
        .count();

    assert_eq!(
        restart_count, 1,
        "expected exactly one restart for app when container and config both changed (socket-activated case), got {restart_count}"
    );
}

#[test]
fn config_file_change_no_restart_for_stopped_container() {
    let config_path = "/etc/runner/env";
    let desired = config_desired_state(
        vec![
            config_file_workload(config_path, "KEY=new_value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![config_path.to_string()],
    );
    // Observed: container present but INACTIVE — intentionally stopped.
    // ObservedUnit names are runtime names (app.service), not quadlet names (app.container).
    let observed = config_observed_state_with_units(
        vec![
            config_file_workload(config_path, "KEY=old_value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![inactive_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    assert!(
        !plan.actions.iter().any(|a| {
            a.action_type == core_ops::core::types::PlanActionType::RestartUnit
                && a.target == "app.service"
        }),
        "expected NO RestartUnit for stopped (inactive) container when config file changes"
    );
}

#[test]
fn config_file_remove_no_restart_for_stopped_container() {
    let config_path = "/etc/runner/env";
    // Desired: container only (config file removed)
    let desired = config_desired_state(
        vec![container_workload_with_env_file("app", config_path)],
        vec![],
    );
    // Observed: both present but container INACTIVE — intentionally stopped.
    // ObservedUnit names are runtime names (app.service), not quadlet names (app.container).
    let observed = config_observed_state_with_units(
        vec![
            config_file_workload(config_path, "KEY=old_value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![inactive_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    assert!(
        !plan.actions.iter().any(|a| {
            a.action_type == core_ops::core::types::PlanActionType::RestartUnit
                && a.target == "app.service"
        }),
        "expected NO RestartUnit for stopped (inactive) container when config file is removed"
    );
}

#[test]
fn config_file_add_no_restart_for_new_container() {
    let config_path = "/etc/runner/env";
    // Desired: config file (new) + container (new)
    let desired = config_desired_state(
        vec![
            config_file_workload(config_path, "KEY=value"),
            container_workload_with_env_file("app", config_path),
        ],
        vec![config_path.to_string()],
    );
    // Observed: NEITHER config file nor container
    let observed = config_observed_state(vec![]);

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");

    assert!(
        !plan.actions.iter().any(|a| {
            a.action_type == core_ops::core::types::PlanActionType::RestartUnit
                && a.target == "app.service"
        }),
        "expected NO RestartUnit for new container when config file is added fresh"
    );
}

// T026: plan in Detached state prepends the detached header from the contract
#[test]
fn plan_in_detached_state_prepends_detached_header() {
    use core_ops::core::reconcile::never_run_provenance;
    use core_ops::core::types::{
        ControllerProvenance, DesiredStateProvenance, PersistedProvenanceState, ReconciliationStatus,
        TreeState, PERSISTED_PROVENANCE_SCHEMA_VERSION,
    };

    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = temp_dir("core_ops_repo_plan_detached");
    let rev = init_git_repo(&repo, "example-host");

    let host_quadlets = temp_dir("core_ops_host_plan_detached").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("create host quadlets");

    let state_dir = temp_dir("core_ops_state_plan_detached");
    fs::create_dir_all(&state_dir).expect("create state dir");
    let state_file = state_dir.join("status.json");

    // Build a detached state with last_applied_revision = rev
    let mut reconciliation = never_run_provenance();
    reconciliation.status = ReconciliationStatus::Success;
    reconciliation.last_applied_revision = Some(rev.clone());
    reconciliation.last_attempted_revision = Some(rev.clone());
    reconciliation.last_started_at = Some("2026-01-01T00:00:00Z".to_string());
    reconciliation.last_finished_at = Some("2026-01-01T00:01:00Z".to_string());
    let state = PersistedProvenanceState {
        schema_version: PERSISTED_PROVENANCE_SCHEMA_VERSION,
        controller: ControllerProvenance {
            version: None,
            revision: None,
            build_time: None,
            tree_state: TreeState::Unknown,
        },
        desired_state: DesiredStateProvenance {
            repository: repo.to_str().unwrap().to_string(),
            requested_ref: "main".to_string(),
            last_observed_revision: None,
            last_observed_at: None,
            layout_version: None,
        },
        reconciliation,
        detached: true,
    };
    write_persisted_state(&state_file, &state).expect("write detached state");

    let _guard = EnvGuard {
        key: STATE_FILE_ENV.to_string(),
        previous: std::env::var_os(STATE_FILE_ENV),
    };
    std::env::set_var(STATE_FILE_ENV, &state_file);

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|_, _| Ok(()),
    };

    let output = plan_cmd::plan(&deps, false).expect("plan in detached state should succeed");
    let summary = strip_ansi(&output.summary);

    // Verify detached header is prepended
    assert!(
        summary.starts_with("[DETACHED] plan computed against detached revision "),
        "summary should start with detached header, got: {summary}"
    );
    assert!(
        summary.contains(&rev),
        "detached header should contain the detached revision"
    );
    assert!(
        summary.contains("re-attaching to main"),
        "detached header should mention the requested_ref"
    );

    // Verify the plan body is still present after the header
    assert!(
        summary.contains("Plan for "),
        "plan body should follow the detached header"
    );

    let _ = fs::remove_dir_all(state_dir);
    let _ = fs::remove_dir_all(host_quadlets);
    let _ = fs::remove_dir_all(repo);
}

// ── Template instances in plan output (operator-output/Plan entry instances) ──

const TEMPLATE_FILE: &str = "site-build@.container";
const TEMPLATE_ENV: &str = "/etc/site-build/env";

fn template_workload(contents: &str) -> Workload {
    Workload {
        name: "site-build@".to_string(),
        quadlet_type: QuadletType::Container,
        quadlet_contents: contents.to_string(),
        systemd_unit_name: TEMPLATE_FILE.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

/// Runs stateless `plan` against in-memory desired and observed state where
/// `site-build@main.service` is a running instance of the observed template.
fn plan_with_running_instance(
    desired: Vec<Workload>,
    observed: Vec<Workload>,
    restart_template_instances: bool,
) -> (serde_json::Value, String) {
    let config_paths = desired
        .iter()
        .filter(|w| w.quadlet_type == QuadletType::ConfigFile)
        .map(|w| w.systemd_unit_name.clone())
        .collect();
    let desired_state = config_desired_state(desired, config_paths);
    let mut observed_state = config_observed_state(observed);
    observed_state.template_instances.insert(
        TEMPLATE_FILE.to_string(),
        vec!["site-build@main.service".to_string()],
    );
    let deps = ReconcileDependencies {
        load_desired: &|| Ok(desired_state.clone()),
        read_observed: &|_| Ok(observed_state.clone()),
        apply_plan: &|_, _| Ok(()),
        restart_template_instances,
    };
    let output = plan_cmd::plan_stateless(&deps, false).expect("plan");
    let machine = serde_json::from_str(&output.machine).expect("plan json");
    (machine, strip_ansi(&output.summary))
}

fn entry_for<'a>(machine: &'a serde_json::Value, object: &str) -> &'a serde_json::Value {
    machine["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|entry| entry["object"]["name"] == object)
        .unwrap_or_else(|| panic!("no entry for {object}: {machine}"))
}

#[test]
fn plan_lists_running_instances_of_a_changed_template() {
    let (machine, summary) = plan_with_running_instance(
        vec![template_workload("[Container]\nImage=b\n")],
        vec![template_workload("[Container]\nImage=a\n")],
        false,
    );
    let entry = entry_for(&machine, TEMPLATE_FILE);
    assert_eq!(entry["action"], "update");
    assert_eq!(
        entry["instances"],
        serde_json::json!([{"unit": "site-build@main.service", "disposition": "keeps_old_definition"}])
    );
    assert_eq!(machine["summary"]["changed_count"], 1);
    assert_eq!(machine["summary"]["total_count"], 1);
    assert!(!machine["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["object"]["name"] == "site-build@main.service"));

    let line = "instance site-build@main.service keeps the old definition until its next start";
    let entry_at = summary.find("container/site-build@.container").expect("entry line");
    let line_at = summary.find(line).unwrap_or_else(|| panic!("{summary}"));
    let diff_at = summary.find("Δ content").unwrap_or_else(|| panic!("{summary}"));
    assert!(entry_at < line_at && line_at < diff_at, "{summary}");
}

#[test]
fn plan_previews_instance_restarts_with_the_flag() {
    let (machine, summary) = plan_with_running_instance(
        vec![template_workload("[Container]\nImage=b\n")],
        vec![template_workload("[Container]\nImage=a\n")],
        true,
    );
    assert_eq!(
        entry_for(&machine, TEMPLATE_FILE)["instances"][0]["disposition"],
        "restart"
    );
    assert!(summary.contains("instance site-build@main.service will be restarted"));
}

#[test]
fn plan_lists_instances_stopped_by_template_removal() {
    let (machine, summary) = plan_with_running_instance(
        Vec::new(),
        vec![template_workload("[Container]\n")],
        false,
    );
    let entry = entry_for(&machine, TEMPLATE_FILE);
    assert_eq!(entry["action"], "delete");
    assert_eq!(entry["instances"][0]["disposition"], "stop");
    assert!(summary.contains("instance site-build@main.service will be stopped"));
}

#[test]
fn plan_lists_instances_of_an_unchanged_template_after_a_config_change() {
    let contents = format!("[Container]\nImage=a\nEnvironmentFile={TEMPLATE_ENV}\n");
    let (machine, summary) = plan_with_running_instance(
        vec![
            template_workload(&contents),
            config_file_workload(TEMPLATE_ENV, "B=2\n"),
        ],
        vec![
            template_workload(&contents),
            config_file_workload(TEMPLATE_ENV, "B=1\n"),
        ],
        false,
    );
    let entry = entry_for(&machine, TEMPLATE_FILE);
    assert_eq!(entry["action"], "no_op");
    assert_eq!(
        entry["instances"],
        serde_json::json!([{"unit": "site-build@main.service", "disposition": "keeps_old_definition"}])
    );
    assert_eq!(machine["summary"]["changed_count"], 1);
    assert_eq!(machine["summary"]["unchanged_count"], 1);
    let unchanged_at = summary.find("Unchanged").expect("unchanged group");
    let line_at = summary
        .find("instance site-build@main.service keeps the old definition until its next start")
        .unwrap_or_else(|| panic!("{summary}"));
    assert!(unchanged_at < line_at, "{summary}");
}

#[test]
fn plan_omits_instances_without_running_instances() {
    let desired_state = config_desired_state(vec![template_workload("[Container]\nImage=b\n")], Vec::new());
    let observed_state = config_observed_state(vec![template_workload("[Container]\nImage=a\n")]);
    let deps = ReconcileDependencies {
        load_desired: &|| Ok(desired_state.clone()),
        read_observed: &|_| Ok(observed_state.clone()),
        apply_plan: &|_, _| Ok(()),
        restart_template_instances: true,
    };
    let output = plan_cmd::plan_stateless(&deps, false).expect("plan");
    let machine: serde_json::Value = serde_json::from_str(&output.machine).expect("json");
    let entry = entry_for(&machine, TEMPLATE_FILE);
    assert_eq!(entry["action"], "update");
    assert!(entry.get("instances").is_none(), "{entry}");
    assert!(!strip_ansi(&output.summary).contains("instance "));
}

#[test]
fn socket_and_consumed_config_change_while_the_service_runs_restart_it_once() {
    use core_ops::core::types::PlanActionType;
    let config_path = "/etc/runner/env";
    let socket = |listen: &str| Workload {
        name: "app".to_string(),
        quadlet_type: QuadletType::Socket,
        quadlet_contents: format!("[Socket]\nListenStream={listen}\n"),
        systemd_unit_name: "app.socket".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    let desired = config_desired_state(
        vec![
            config_file_workload(config_path, "KEY=new_value"),
            container_workload_with_env_file("app", config_path),
            socket("127.0.0.1:8080"),
        ],
        vec![config_path.to_string()],
    );
    let observed = config_observed_state_with_units(
        vec![
            config_file_workload(config_path, "KEY=old_value"),
            container_workload_with_env_file("app", config_path),
            socket("8080"),
        ],
        vec![active_unit("app.service")],
    );

    let plan = core_ops::core::planner::plan(&desired, &observed).expect("plan");
    let app_service: Vec<_> = plan
        .actions
        .iter()
        .filter(|a| a.target == "app.service" || a.target == "app.container")
        .map(|a| a.action_type.clone())
        .collect();
    assert_eq!(
        app_service,
        vec![PlanActionType::StopUnit, PlanActionType::StartUnit],
        "{:?}",
        plan.actions
    );
    let stop = plan
        .actions
        .iter()
        .position(|a| a.action_type == PlanActionType::StopUnit)
        .expect("stop");
    let socket_restart = plan
        .actions
        .iter()
        .position(|a| a.action_type == PlanActionType::RestartUnit && a.target == "app.socket")
        .expect("socket restart");
    let start = plan
        .actions
        .iter()
        .position(|a| a.action_type == PlanActionType::StartUnit && a.target == "app.service")
        .expect("start");
    assert!(stop < socket_restart && socket_restart < start);
}

// ── Activated service in plan output (operator-output/Plan entry activated service) ──

fn unit_file(file_name: &str, quadlet_type: QuadletType, contents: &str) -> Workload {
    Workload {
        name: file_name
            .rsplit_once('.')
            .filter(|_| quadlet_type != QuadletType::SocketDropIn)
            .map_or(file_name, |(stem, _)| stem)
            .to_string(),
        quadlet_type,
        quadlet_contents: contents.to_string(),
        systemd_unit_name: file_name.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

fn socket_file(file_name: &str, contents: &str) -> Workload {
    unit_file(file_name, QuadletType::Socket, contents)
}

/// Runs stateless `plan` against in-memory desired and observed state with
/// the given runtime units.
fn plan_with_units(
    desired: Vec<Workload>,
    observed: Vec<Workload>,
    units: Vec<ObservedUnit>,
) -> (serde_json::Value, String) {
    let desired_state = config_desired_state(desired, Vec::new());
    let observed_state = config_observed_state_with_units(observed, units);
    let deps = ReconcileDependencies {
        load_desired: &|| Ok(desired_state.clone()),
        read_observed: &|_| Ok(observed_state.clone()),
        apply_plan: &|_, _| Ok(()),
        restart_template_instances: false,
    };
    let output = plan_cmd::plan_stateless(&deps, false).expect("plan");
    let machine = serde_json::from_str(&output.machine).expect("plan json");
    (machine, strip_ansi(&output.summary))
}

const SOCKET_V1: &str = "[Socket]\nListenStream=8080\n";
const SOCKET_V2: &str = "[Socket]\nListenStream=127.0.0.1:8080\n";

fn stop_start(unit: &str) -> serde_json::Value {
    serde_json::json!({"unit": unit, "disposition": "stop_start"})
}

fn has_entry(machine: &serde_json::Value, object: &str) -> bool {
    machine["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .any(|entry| entry["object"]["name"] == object)
}

#[test]
fn plan_shows_the_activated_service_of_a_socket_changed_while_its_service_runs() {
    let (machine, summary) = plan_with_units(
        vec![socket_file("traefik.socket", SOCKET_V2)],
        vec![socket_file("traefik.socket", SOCKET_V1)],
        vec![active_unit("traefik.service")],
    );
    let entry = entry_for(&machine, "traefik.socket");
    assert_eq!(entry["action"], "update");
    assert_eq!(entry["activated_service"], stop_start("traefik.service"));
    assert!(!has_entry(&machine, "traefik.service"), "{machine}");
    assert_eq!(machine["summary"]["changed_count"], 1);
    assert_eq!(machine["summary"]["total_count"], 1);

    let line = "service traefik.service will be stopped for the socket change and started again";
    let entry_at = summary.find("[~] socket/traefik.socket").unwrap_or_else(|| panic!("{summary}"));
    let line_at = summary.find(line).unwrap_or_else(|| panic!("{summary}"));
    let diff_at = summary.find('Δ').unwrap_or_else(|| panic!("{summary}"));
    assert!(entry_at < line_at && line_at < diff_at, "{summary}");
}

#[test]
fn plan_shows_the_activated_service_of_a_socket_added_to_a_running_service() {
    let app = unit_file("app.container", QuadletType::Container, "[Container]\nImage=a\n");
    let (machine, _) = plan_with_units(
        vec![socket_file("app.socket", SOCKET_V1), app.clone()],
        vec![app],
        vec![active_unit("app.service")],
    );
    let entry = entry_for(&machine, "app.socket");
    assert_eq!(entry["action"], "create");
    assert_eq!(entry["activated_service"], stop_start("app.service"));
}

#[test]
fn plan_has_no_activated_service_when_the_service_is_inactive() {
    let (machine, summary) = plan_with_units(
        vec![socket_file("traefik.socket", SOCKET_V2)],
        vec![socket_file("traefik.socket", SOCKET_V1)],
        vec![inactive_unit("traefik.service")],
    );
    assert!(entry_for(&machine, "traefik.socket")
        .get("activated_service")
        .is_none());
    assert!(!summary.contains("will be stopped for the socket change"), "{summary}");
}

#[test]
fn plan_puts_the_activated_service_on_the_changed_drop_in_only() {
    let dropin = |contents: &str| {
        unit_file("alpha.socket.d/10-listen.conf", QuadletType::SocketDropIn, contents)
    };
    let (machine, _) = plan_with_units(
        vec![socket_file("alpha.socket", SOCKET_V1), dropin("[Socket]\nBacklog=2\n")],
        vec![socket_file("alpha.socket", SOCKET_V1), dropin("[Socket]\nBacklog=1\n")],
        vec![active_unit("alpha.socket"), active_unit("alpha.service")],
    );
    let entries = machine["entries"].as_array().expect("entries");
    let dropin_entry = entries
        .iter()
        .find(|entry| {
            entry["object"]["name"]
                .as_str()
                .is_some_and(|name| name.contains("10-listen.conf"))
        })
        .unwrap_or_else(|| panic!("no drop-in entry: {machine}"));
    assert_eq!(dropin_entry["activated_service"], stop_start("alpha.service"));
    let socket_entry = entry_for(&machine, "alpha.socket");
    assert_eq!(socket_entry["action"], "no_op");
    assert!(socket_entry.get("activated_service").is_none(), "{machine}");
}

#[test]
fn plan_puts_the_activated_service_on_both_sockets_of_one_running_service() {
    let service = "Service=traefik.service\n";
    let (machine, _) = plan_with_units(
        vec![
            socket_file("http.socket", &format!("{SOCKET_V2}{service}")),
            socket_file("https.socket", &format!("[Socket]\nListenStream=443\n{service}")),
        ],
        vec![
            socket_file("http.socket", &format!("{SOCKET_V1}{service}")),
            socket_file("https.socket", &format!("[Socket]\nListenStream=8443\n{service}")),
        ],
        vec![active_unit("traefik.service")],
    );
    for socket in ["http.socket", "https.socket"] {
        assert_eq!(
            entry_for(&machine, socket)["activated_service"],
            stop_start("traefik.service"),
            "{machine}"
        );
    }
}

#[test]
fn plan_has_no_activated_service_for_a_template_socket() {
    let (machine, summary) = plan_with_units(
        vec![
            socket_file("app@.socket", SOCKET_V2),
            unit_file("app@.container", QuadletType::Container, "[Container]\nImage=b\n"),
        ],
        vec![
            socket_file("app@.socket", SOCKET_V1),
            unit_file("app@.container", QuadletType::Container, "[Container]\nImage=a\n"),
        ],
        vec![active_unit("app@.service")],
    );
    assert!(
        machine["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .all(|entry| entry.get("activated_service").is_none()),
        "{machine}"
    );
    assert!(!summary.contains("will be stopped for the socket change"), "{summary}");
}

#[test]
fn plan_has_no_activated_service_for_an_accepting_socket() {
    let (machine, summary) = plan_with_units(
        vec![socket_file("echo.socket", "[Socket]\nListenStream=127.0.0.1:7\nAccept=yes\n")],
        vec![socket_file("echo.socket", "[Socket]\nListenStream=7\nAccept=yes\n")],
        vec![active_unit("echo.socket"), active_unit("echo.service")],
    );
    let entry = entry_for(&machine, "echo.socket");
    assert_eq!(entry["action"], "update");
    assert!(entry.get("activated_service").is_none(), "{machine}");
    assert!(!summary.contains("will be stopped for the socket change"), "{summary}");
}

// ── Socket changes restart no dependents (quadlet-artifacts) ──

/// Plans a change of `app.socket` whose unchanged `app.container` names it in
/// `Sockets=` and `After=`, with `app.socket` listening and `app.service` in
/// the given runtime state.
fn plan_socket_change_with_unchanged_consumer(
    service: ObservedUnit,
) -> (serde_json::Value, String) {
    let app = unit_file(
        "app.container",
        QuadletType::Container,
        "[Container]\nImage=a\n[Unit]\nAfter=app.socket\n[Service]\nSockets=app.socket\n",
    );
    plan_with_units(
        vec![socket_file("app.socket", SOCKET_V2), app.clone()],
        vec![socket_file("app.socket", SOCKET_V1), app],
        vec![active_unit("app.socket"), service],
    )
}

fn assert_consumer_is_unchanged(machine: &serde_json::Value, summary: &str) {
    assert_eq!(
        entry_for(machine, "app.container")["action"],
        "no_op",
        "{machine}"
    );
    assert_eq!(machine["summary"]["changed_count"], 1, "{machine}");
    assert!(!summary.contains("[↻]"), "{summary}");
}

#[test]
fn socket_change_while_its_service_runs_leaves_the_consumer_unchanged() {
    let (machine, summary) = plan_socket_change_with_unchanged_consumer(active_unit("app.service"));
    assert_consumer_is_unchanged(&machine, &summary);
    assert_eq!(
        entry_for(&machine, "app.socket")["activated_service"],
        stop_start("app.service")
    );
}

#[test]
fn socket_change_while_its_service_is_inactive_leaves_the_consumer_unchanged() {
    let (machine, summary) =
        plan_socket_change_with_unchanged_consumer(inactive_unit("app.service"));
    assert_consumer_is_unchanged(&machine, &summary);
}

// ── On-demand units (operator-output) ──

const DEPLOY: &str =
    "[Container]\nImage=a\n\n[Service]\nType=oneshot\n\n[X-CoreOps]\nActivation=on-demand\n";

fn failed_unit(unit_name: &str, result: &str) -> ObservedUnit {
    ObservedUnit {
        unit_name: unit_name.to_string(),
        active_state: UnitActiveState::Failed,
        enabled_state: EnabledState::Disabled,
        load_state: Some("loaded".to_string()),
        unit_file_state: None,
        result: Some(result.to_string()),
    }
}

#[test]
fn plan_prints_the_failed_run_of_an_on_demand_unit() {
    let deploy = unit_file("site-deploy.container", QuadletType::Container, DEPLOY);
    let (machine, summary) = plan_with_units(
        vec![deploy.clone()],
        vec![deploy],
        vec![failed_unit("site-deploy.service", "exit-code")],
    );

    let unchanged = summary
        .find("Unchanged")
        .unwrap_or_else(|| panic!("{summary}"));
    let entry = summary[unchanged..]
        .find("container/site-deploy.container")
        .map(|at| unchanged + at)
        .unwrap_or_else(|| panic!("{summary}"));
    let line = "\n    last run failed: exit-code; on-demand units are not started by core-ops\n";
    let line_at = summary.find(line).unwrap_or_else(|| panic!("{summary}"));
    assert!(entry < line_at, "{summary}");
    assert_eq!(
        summary[entry..line_at].matches('\n').count(),
        0,
        "line must follow the entry directly: {summary}"
    );

    let entry = entry_for(&machine, "site-deploy.container");
    assert_eq!(entry["action"], "no_op", "{machine}");
    let causes = entry["causes"].as_array().expect("causes");
    assert_eq!(causes.len(), 1, "{machine}");
    assert_eq!(causes[0]["kind"], "runtime_variance", "{machine}");
    assert_eq!(
        causes[0]["summary"], "on-demand unit's last run failed: exit-code",
        "{machine}"
    );
    assert_eq!(machine["summary"]["changed_count"], 0, "{machine}");
    assert_eq!(machine["summary"]["unchanged_count"], 1, "{machine}");
    assert_eq!(machine["summary"]["blocked_count"], 0, "{machine}");
}

#[test]
fn plan_prints_nothing_beneath_a_successful_on_demand_unit() {
    let deploy = unit_file("site-deploy.container", QuadletType::Container, DEPLOY);
    let mut unit = failed_unit("site-deploy.service", "success");
    unit.active_state = UnitActiveState::Inactive;
    let (machine, summary) = plan_with_units(vec![deploy.clone()], vec![deploy], vec![unit]);
    assert!(!summary.contains("last run failed"), "{summary}");
    let entry = entry_for(&machine, "site-deploy.container");
    assert_eq!(entry["action"], "no_op", "{machine}");
    assert!(
        entry["causes"].as_array().is_none_or(|causes| causes.is_empty()),
        "{machine}"
    );
}

// ── Enablement recovery (unit-activation) ──

#[test]
fn plan_shows_the_reenable_of_a_timer_disabled_out_of_band_as_recover() {
    let timer = unit_file(
        "site-fetch.timer",
        QuadletType::Timer,
        "[Timer]\nOnBootSec=1h\n\n[Install]\nWantedBy=timers.target\n",
    );
    let mut unit = active_unit("site-fetch.timer");
    unit.unit_file_state = Some("disabled".to_string());
    let (machine, summary) = plan_with_units(vec![timer.clone()], vec![timer], vec![unit]);

    let entry = entry_for(&machine, "site-fetch.timer");
    assert_eq!(entry["action"], "recover", "{machine}");
    let causes = entry["causes"].as_array().expect("causes");
    assert!(
        causes.iter().any(|cause| cause["summary"]
            .as_str()
            .is_some_and(|text| text.contains("unit not enabled: disabled"))),
        "{machine}"
    );
    assert!(summary.contains("unit not enabled: disabled"), "{summary}");
}

#[test]
fn cli_plan_fails_on_same_container_in_two_subdirectories() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let repo = temp_dir("core_ops_repo_plan_duplicate_observed");
    let rev = init_git_repo(&repo, "example-host");

    let host_quadlets = temp_dir("core_ops_host_plan_duplicate_observed").join("core-ops");
    for sub in ["a", "b"] {
        fs::create_dir_all(host_quadlets.join(sub)).expect("create subdirectory");
        fs::write(
            host_quadlets.join(sub).join("app.container"),
            "[Container]\nImage=alpine\n",
        )
        .expect("write container");
    }
    let systemd_units = temp_dir("core_ops_units_plan_duplicate_observed");
    fs::create_dir_all(&systemd_units).expect("create systemd unit dir");

    let state_file = temp_dir("core_ops_plan_duplicate_observed_state.json");
    persist_never_run_state(&state_file, repo.to_str().expect("repo path"), &rev)
        .expect("write init state");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_core-ops"))
        .arg("plan")
        .arg("--quadlet-dir")
        .arg(host_quadlets.to_str().expect("quadlet dir"))
        .env(STATE_FILE_ENV, &state_file)
        .env(HOST_OVERRIDE_ENV, "example-host")
        .env(core_ops::io::systemd::SYSTEMD_UNIT_DIR_ENV, &systemd_units)
        .output()
        .expect("run core-ops plan");

    assert!(!output.status.success(), "plan succeeded: {:?}", output);
    // miette wraps long messages with `│` gutters; compare without them.
    let squash = |value: &str| -> String {
        value
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '│')
            .collect()
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    let expected = format!(
        "duplicate observed unit: app.service: {} and {}",
        host_quadlets.join("a/app.container").display(),
        host_quadlets.join("b/app.container").display()
    );
    assert!(squash(&stderr).contains(&squash(&expected)), "stderr: {stderr}");
}

// ---- quadlet-artifacts/Shadowed artifacts are blocked, Foreign drop-ins are reported ----

/// A stateless source repository desiring `alpha.container`, and a generator
/// directory with an empty managed root `core-ops/` below it.
fn shadowing_fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(repo.join("services/alpha/quadlet")).expect("services dir");
    fs::create_dir_all(repo.join("hosts/example")).expect("hosts dir");
    fs::write(
        repo.join("services/alpha/quadlet/alpha.container"),
        "[Container]\nImage=alpine\n",
    )
    .expect("write alpha.container");
    fs::write(
        repo.join("hosts/example/host.yaml"),
        "host: example\nservices:\n  - alpha\n",
    )
    .expect("write host.yaml");
    let generator = tmp.path().join("containers-systemd");
    fs::create_dir_all(generator.join("core-ops")).expect("managed root");
    let stub = tmp.path().join("bin/systemctl");
    fs::create_dir_all(stub.parent().expect("bin dir")).expect("bin dir");
    fs::write(
        &stub,
        "#!/bin/sh\ncase \"$1\" in\n  show) echo ActiveState=active; echo UnitFileState=enabled ;;\n  is-system-running) echo running ;;\nesac\nexit 0\n",
    )
    .expect("write systemctl stub");
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).expect("chmod stub");
    }
    (tmp, repo, generator)
}

/// Runs `plan` in JSON and human form and returns the `alpha.container`
/// entry plus the human output.
fn plan_alpha_entry(
    repo: &std::path::Path,
    generator: &std::path::Path,
    adopt: bool,
) -> (serde_json::Value, String) {
    let run = |format: &str| {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_core-ops"));
        command
            .arg("plan")
            .arg("--source-repo")
            .arg(repo)
            .arg("--host")
            .arg("example")
            .arg("--quadlet-dir")
            .arg(generator.join("core-ops"))
            .arg(format)
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    generator.with_file_name("bin").display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            );
        if adopt {
            command.arg("--adopt");
        }
        let output = command.output().expect("run core-ops plan");
        assert!(output.status.success(), "plan failed: {output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let parsed: serde_json::Value = serde_json::from_str(run("--json").trim()).expect("plan JSON");
    let entry = parsed["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|entry| entry["object"]["name"] == "alpha.container")
        .cloned()
        .expect("alpha.container entry");
    (entry, strip_ansi(&run("--verbose")))
}

#[test]
fn plan_blocks_artifact_shadowed_from_another_tools_directory() {
    let (_tmp, repo, generator) = shadowing_fixture();
    fs::create_dir_all(generator.join("other-tool")).expect("other tool dir");
    let shadow = generator.join("other-tool/alpha.container");
    fs::write(&shadow, "[Container]\nImage=other\n").expect("write shadow");
    let cause = format!("shadowed by {}", shadow.display());

    for adopt in [false, true] {
        let (entry, human) = plan_alpha_entry(&repo, &generator, adopt);
        assert_eq!(entry["action"], "blocked", "adopt={adopt}: {entry}");
        assert_eq!(entry["causes"][0]["summary"], cause.as_str(), "adopt={adopt}");
        assert!(human.contains(&cause), "adopt={adopt}: {human}");
    }
    assert!(shadow.exists());
}

#[test]
fn plan_blocks_foreign_top_level_file_without_adopt() {
    let (_tmp, repo, generator) = shadowing_fixture();
    let shadow = generator.join("alpha.container");
    fs::write(&shadow, "[Container]\nImage=other\n").expect("write shadow");
    let cause = format!("shadowed by {}; rerun with --adopt", shadow.display());

    let (entry, human) = plan_alpha_entry(&repo, &generator, false);

    assert_eq!(entry["action"], "blocked", "{entry}");
    assert_eq!(entry["causes"][0]["summary"], cause.as_str());
    assert!(human.contains(&cause), "{human}");
}

#[test]
fn plan_reports_foreign_dropin_without_changing_classification() {
    let (_tmp, repo, generator) = shadowing_fixture();
    fs::write(
        generator.join("core-ops/alpha.container"),
        "[Container]\nImage=alpine\n",
    )
    .expect("write managed alpha.container");
    let dropin = generator.join("alpha.container.d");
    fs::create_dir_all(&dropin).expect("drop-in dir");
    fs::write(dropin.join("override.conf"), "[Container]\nEnvironment=X=1\n")
        .expect("write drop-in");
    let note = format!("modified by drop-in {}", dropin.display());

    let (entry, human) = plan_alpha_entry(&repo, &generator, false);

    assert_eq!(entry["action"], "no_op", "{entry}");
    assert_eq!(entry["notes"][0], note.as_str(), "{entry}");
    assert!(human.contains(&note), "{human}");
}

#[test]
fn stateless_plan_adopts_top_level_file_only_with_adopt() {
    let (_tmp, repo, generator) = shadowing_fixture();
    let top_level = generator.join("alpha.container");
    fs::write(&top_level, "[Container]\nImage=alpine\n").expect("write top-level file");
    let reason = format!("adopted from {}", top_level.display());

    let (entry, _) = plan_alpha_entry(&repo, &generator, false);
    assert_eq!(entry["action"], "blocked", "{entry}");

    let (entry, human) = plan_alpha_entry(&repo, &generator, true);
    assert_eq!(entry["action"], "update", "{entry}");
    assert_eq!(entry["causes"][0]["summary"], reason.as_str());
    assert!(human.contains(&reason), "{human}");
    assert!(top_level.exists(), "plan must not touch the top-level file");
}
