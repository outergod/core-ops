use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::integration::env_lock::path_lock;
use core_ops::core::types::{
    Boundaries, BoundaryScope, DesiredState, EnabledState, Invariant, QuadletType, RestartPolicy,
    UnitActiveState, Workload,
};
use core_ops::core::verify::verify_state;
use core_ops::io::observed::{build_observed_snapshot, read_observed_state};

fn temp_dir(prefix: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    path.push(format!("{prefix}_{nanos}"));
    path
}

fn socket_dropin_workload(name: &str, contents: &str) -> Workload {
    Workload {
        name: name.to_string(),
        quadlet_type: QuadletType::SocketDropIn,
        quadlet_contents: contents.to_string(),
        systemd_unit_name: name.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

#[test]
fn observed_state_ignores_unmanaged_socket_dropins() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let quadlet_dir = temp_dir("core_ops_socket_dropins_quadlets");
    std::fs::create_dir_all(&quadlet_dir).expect("create quadlet dir");

    let systemd_dir = temp_dir("core_ops_socket_dropins_systemd");
    std::fs::create_dir_all(&systemd_dir).expect("create systemd dir");
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd_dir);
    let _guard = EnvGuard {
        key: "CORE_OPS_SYSTEMD_UNIT_DIR",
    };

    let socket_path = systemd_dir.join("alpha.socket");
    let socket_contents = "# managed-by: core-ops\n[Socket]\nListenStream=127.0.0.1:8080\n";
    std::fs::write(&socket_path, socket_contents).expect("write socket");

    let dropin_dir = systemd_dir.join("alpha.socket.d");
    std::fs::create_dir_all(&dropin_dir).expect("create dropin dir");
    let known_path = dropin_dir.join("10-known.conf");
    let unknown_path = dropin_dir.join("20-unknown.conf");
    std::fs::write(&known_path, "Known=1").expect("write known dropin");
    std::fs::write(&unknown_path, "Unknown=1").expect("write unknown dropin");

    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![socket_dropin_workload(
            "alpha.socket.d/10-known.conf",
            "Known=1",
        )],
        mount_declarations: Vec::new(),
        mount_dependencies: Vec::new(),
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };

    let observed = read_observed_state(&quadlet_dir, Some(&desired), Some("obs".to_string()))
        .expect("observed");

    let names: Vec<_> = observed
        .workloads
        .iter()
        .map(|w| w.systemd_unit_name.as_str())
        .collect();
    assert!(names.contains(&"alpha.socket.d/10-known.conf"));
    assert!(!names.contains(&"alpha.socket.d/20-unknown.conf"));
}

#[test]
fn observed_state_includes_unmanaged_socket_service() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let quadlet_dir = temp_dir("core_ops_socket_service_quadlets");
    std::fs::create_dir_all(&quadlet_dir).expect("create quadlet dir");
    let systemd_dir = temp_dir("core_ops_socket_service_systemd");
    std::fs::create_dir_all(&systemd_dir).expect("create systemd dir");
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd_dir);
    let _guard = EnvGuard {
        key: "CORE_OPS_SYSTEMD_UNIT_DIR",
    };

    // systemctl stub: legacy.service is active, every other unit inactive.
    let bin_dir = temp_dir("core_ops_socket_service_bin");
    std::fs::create_dir_all(&bin_dir).expect("create bin dir");
    let stub = bin_dir.join("systemctl");
    std::fs::write(
        &stub,
        "#!/bin/sh\n\
if [ \"$1\" = show ] && [ \"$2\" = legacy.service ]; then\n\
  printf 'ActiveState=active\\nUnitFileState=static\\n'\n\
elif [ \"$1\" = show ]; then\n\
  printf 'ActiveState=inactive\\nUnitFileState=disabled\\n'\n\
fi\n\
exit 0\n",
    )
    .expect("write stub");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let old_path = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", bin_dir.display(), old_path));
    let _path_guard = PathGuard { previous: old_path };

    let socket = Workload {
        name: "http".to_string(),
        quadlet_type: QuadletType::Socket,
        quadlet_contents: "[Socket]\nListenStream=80\nService=legacy.service\n".to_string(),
        systemd_unit_name: "http.socket".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![socket],
        mount_declarations: Vec::new(),
        mount_dependencies: Vec::new(),
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };

    let observed = read_observed_state(&quadlet_dir, Some(&desired), Some("obs".to_string()))
        .expect("observed");

    let legacy = observed
        .units
        .iter()
        .find(|unit| unit.unit_name == "legacy.service")
        .expect("legacy.service observed");
    assert_eq!(legacy.active_state, UnitActiveState::Active);
    assert!(observed
        .workloads
        .iter()
        .all(|w| !w.systemd_unit_name.contains("legacy")));
    let snapshot = build_observed_snapshot(&observed, Some(&desired), "scope");
    assert!(snapshot
        .objects
        .iter()
        .all(|object| !object.object_id.contains("legacy")));
    assert!(verify_state(&desired, &observed)
        .iter()
        .all(|result| !result.target.contains("legacy")));
}

struct PathGuard {
    previous: String,
}

impl Drop for PathGuard {
    fn drop(&mut self) {
        std::env::set_var("PATH", &self.previous);
    }
}

struct EnvGuard {
    key: &'static str,
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        std::env::remove_var(self.key);
    }
}
