use std::fs;
use std::path::{Path, PathBuf};

use crate::integration::env_lock::path_lock;
use core_ops::core::types::{
    Boundaries, BoundaryScope, DesiredState, EnabledState, Invariant, MountDeclaration,
    MountDependency, MountVerificationMode, PathDependencyMode, PlanAction, PlanActionType,
    QuadletType, ReconciliationPlan, RestartPolicy, UnitDependencyMode, Workload,
};
use core_ops::io::apply::apply_plan_with_desired;
use core_ops::io::observed::read_observed_state;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mount_management")
}

fn read_scenario(name: &str) -> String {
    fs::read_to_string(fixture_dir().join(name).join("scenario.yaml"))
        .expect("read mount reconcile scenario")
}

#[test]
fn reconcile_fixture_covers_invalid_and_busy_removal_paths() {
    let invalid = read_scenario("invalid-definition");
    let busy = read_scenario("busy-removal");

    assert!(invalid.contains("duplicate-target-path"));
    assert!(invalid.contains("invalid-ownership-boundary"));
    assert!(busy.contains("managed-removal"));
    assert!(busy.contains("busy-unmount-failure"));
    assert!(busy.contains("dependent-service-stop-first"));
}

#[test]
fn observed_state_keeps_managed_native_mounts_visible_for_removal_planning() {
    let _env_lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = std::env::temp_dir().join(format!(
        "core_ops_mount_observed_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    fs::create_dir_all(&temp).expect("temp dir");
    let quadlet_dir = temp.join("quadlets").join("core-ops");
    let systemd_dir = temp.join("systemd");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");
    fs::create_dir_all(&systemd_dir).expect("systemd dir");
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd_dir);
    let _guard = EnvGuard;

    fs::write(
        quadlet_dir.join("immich.container"),
        "[Container]\nImage=docker.io/library/caddy:2.10.2-alpine\n",
    )
    .expect("write container");
    fs::write(
        systemd_dir.join("var-lib-immich-media.mount"),
        "[Unit]\nDescription=Managed stale mount\n\n[Mount]\nWhat=/usr/share/zoneinfo\nWhere=/var/lib/immich/media\nType=none\nOptions=bind,ro\n\n[X-CoreOps]\nCreateMountpoint=true\n",
    )
    .expect("write mount");

    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev-remove".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![Workload {
            name: "immich".to_string(),
            quadlet_type: QuadletType::Container,
            quadlet_contents: "[Container]\nImage=docker.io/library/caddy:2.10.2-alpine\n"
                .to_string(),
            systemd_unit_name: "immich.container".to_string(),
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
    };

    let observed = read_observed_state(&quadlet_dir, Some(&desired), Some("obs".to_string()))
        .expect("read observed");

    assert!(observed
        .workloads
        .iter()
        .any(|workload| workload.systemd_unit_name == "var-lib-immich-media.mount"));
}

#[test]
fn observed_state_keeps_layered_generated_native_mounts_visible_for_removal_planning() {
    let _env_lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = std::env::temp_dir().join(format!(
        "core_ops_mount_observed_layered_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    fs::create_dir_all(&temp).expect("temp dir");
    let quadlet_dir = temp.join("quadlets").join("core-ops");
    let systemd_dir = temp.join("systemd");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");
    fs::create_dir_all(&systemd_dir).expect("systemd dir");
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd_dir);
    let _guard = EnvGuard;

    fs::write(
        quadlet_dir.join("immich.container"),
        "[Container]\nImage=docker.io/library/caddy:2.10.2-alpine\n",
    )
    .expect("write container");
    fs::write(
        systemd_dir.join("var-lib-immich-media.mount"),
        "# Managed by CoreOps\n[Mount]\nWhat=/usr/share/zoneinfo\nWhere=/var/lib/immich/media\nType=none\nOptions=bind,ro\n",
    )
    .expect("write layered-generated mount");

    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev-remove".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![Workload {
            name: "immich".to_string(),
            quadlet_type: QuadletType::Container,
            quadlet_contents: "[Container]\nImage=docker.io/library/caddy:2.10.2-alpine\n"
                .to_string(),
            systemd_unit_name: "immich.container".to_string(),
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
    };

    let observed = read_observed_state(&quadlet_dir, Some(&desired), Some("obs".to_string()))
        .expect("read observed");

    assert!(observed
        .workloads
        .iter()
        .any(|workload| workload.systemd_unit_name == "var-lib-immich-media.mount"));
}

#[test]
fn apply_prepares_target_path_and_starts_mount_before_service() {
    let _env_lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = std::env::temp_dir().join(format!(
        "core_ops_mount_apply_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    fs::create_dir_all(&temp).expect("temp dir");
    let quadlet_dir = temp.join("quadlets").join("core-ops");
    let systemd_dir = temp.join("systemd");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");
    fs::create_dir_all(&systemd_dir).expect("systemd dir");
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd_dir);
    let _guard = EnvGuard;

    let log_path = temp.join("systemctl.log");
    fs::write(&log_path, "").expect("init log");
    write_systemctl_stub(&temp, &log_path);
    let old_path = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", temp.display(), old_path));
    let _path_guard = PathGuard(old_path);

    let target_path = temp.join("mnt/media");
    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![
            Workload {
                name: "var-lib-immich-media".to_string(),
                quadlet_type: QuadletType::Mount,
                quadlet_contents: "[Mount]\nWhere=/var/lib/immich/media\n".to_string(),
                systemd_unit_name: "var-lib-immich-media.mount".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
            Workload {
                name: "immich".to_string(),
                quadlet_type: QuadletType::Container,
                quadlet_contents: "[Container]\nImage=immich\n".to_string(),
                systemd_unit_name: "immich.container".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
        ],
        mount_declarations: vec![MountDeclaration {
            id: "immich-media".to_string(),
            target_path: target_path.to_string_lossy().to_string(),
            source: "nas:/media".to_string(),
            fstype: "nfs".to_string(),
            mount_options: vec!["rw".to_string()],
            network_backed: true,
            automount: false,
            verification_mode: MountVerificationMode::UnitAndPath,
            prepared_path: Some(core_ops::core::types::PreparedTargetPath {
                path: target_path.to_string_lossy().to_string(),
                create_if_missing: true,
            }),
        }],
        mount_dependencies: vec![MountDependency {
            service_name: "immich".to_string(),
            mount_ids: vec!["immich-media".to_string()],
            consumed_paths: vec![target_path.to_string_lossy().to_string()],
            path_dependency_mode: PathDependencyMode::RequiresMountsFor,
            unit_dependency_mode: UnitDependencyMode::AfterAndRequires,
        }],
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };
    let plan = ReconciliationPlan {
        plan_id: "plan:test".to_string(),
        desired_revision_id: "rev".to_string(),
        observed_revision_id: None,
        actions: vec![
            action(
                PlanActionType::PreparePath,
                target_path.to_string_lossy().as_ref(),
            ),
            action(PlanActionType::WriteQuadlet, "var-lib-immich-media.mount"),
            action(PlanActionType::WriteQuadlet, "immich.container"),
            action(PlanActionType::ReloadSystemd, "var-lib-immich-media.mount"),
            action(PlanActionType::StartUnit, "var-lib-immich-media.mount"),
            action(PlanActionType::StartUnit, "immich.container"),
        ],
        safety_checks: Vec::new(),
        expected_outcomes: Vec::new(),
    };

    apply_plan_with_desired(&plan, &desired, &quadlet_dir, true).expect("apply");

    assert!(target_path.exists());
    assert!(systemd_dir.join("var-lib-immich-media.mount").exists());
    let log_contents = fs::read_to_string(&log_path).expect("read log");
    let mount_start = log_contents
        .find("start var-lib-immich-media.mount")
        .expect("mount start");
    let service_start = log_contents
        .find("start immich.service")
        .expect("service start");
    assert!(mount_start < service_start);
}

#[test]
fn apply_starts_automount_before_service_without_starting_mount_unit() {
    let _env_lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = std::env::temp_dir().join(format!(
        "core_ops_automount_apply_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    fs::create_dir_all(&temp).expect("temp dir");
    let quadlet_dir = temp.join("quadlets").join("core-ops");
    let systemd_dir = temp.join("systemd");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");
    fs::create_dir_all(&systemd_dir).expect("systemd dir");
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd_dir);
    let _guard = EnvGuard;

    let log_path = temp.join("systemctl.log");
    fs::write(&log_path, "").expect("init log");
    write_systemctl_stub(&temp, &log_path);
    let old_path = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", temp.display(), old_path));
    let _path_guard = PathGuard(old_path);

    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![
            Workload {
                name: "srv-immich-media".to_string(),
                quadlet_type: QuadletType::Mount,
                quadlet_contents: "[Mount]\nWhere=/srv/immich/media\n".to_string(),
                systemd_unit_name: "srv-immich-media.mount".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
            Workload {
                name: "srv-immich-media".to_string(),
                quadlet_type: QuadletType::Automount,
                quadlet_contents: "[Automount]\nWhere=/srv/immich/media\n".to_string(),
                systemd_unit_name: "srv-immich-media.automount".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
            Workload {
                name: "immich".to_string(),
                quadlet_type: QuadletType::Container,
                quadlet_contents: "[Container]\nImage=immich\n".to_string(),
                systemd_unit_name: "immich.container".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
        ],
        mount_declarations: vec![MountDeclaration {
            id: "immich-media".to_string(),
            target_path: "/srv/immich/media".to_string(),
            source: "nas:/media".to_string(),
            fstype: "nfs".to_string(),
            mount_options: vec!["rw".to_string()],
            network_backed: true,
            automount: true,
            verification_mode: MountVerificationMode::UnitAndPath,
            prepared_path: None,
        }],
        mount_dependencies: vec![MountDependency {
            service_name: "immich".to_string(),
            mount_ids: vec!["immich-media".to_string()],
            consumed_paths: vec!["/srv/immich/media".to_string()],
            path_dependency_mode: PathDependencyMode::RequiresMountsFor,
            unit_dependency_mode: UnitDependencyMode::AfterAndRequires,
        }],
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };
    let plan = ReconciliationPlan {
        plan_id: "plan:automount".to_string(),
        desired_revision_id: "rev".to_string(),
        observed_revision_id: None,
        actions: vec![
            action(PlanActionType::WriteQuadlet, "srv-immich-media.mount"),
            action(PlanActionType::WriteQuadlet, "srv-immich-media.automount"),
            action(PlanActionType::WriteQuadlet, "immich.container"),
            action(PlanActionType::ReloadSystemd, "srv-immich-media.mount"),
            action(PlanActionType::StartUnit, "srv-immich-media.automount"),
            action(PlanActionType::StartUnit, "immich.container"),
        ],
        safety_checks: Vec::new(),
        expected_outcomes: Vec::new(),
    };

    apply_plan_with_desired(&plan, &desired, &quadlet_dir, true).expect("apply");

    let log_contents = fs::read_to_string(&log_path).expect("read log");
    assert!(log_contents.contains("start srv-immich-media.automount"));
    assert!(log_contents.contains("start immich.service"));
    assert!(!log_contents.contains("start srv-immich-media.mount"));
}

#[cfg(unix)]
#[test]
fn apply_accepts_existing_symlink_mountpoint() {
    use std::os::unix::fs::symlink;

    let _env_lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = std::env::temp_dir().join(format!(
        "core_ops_mount_symlink_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    fs::create_dir_all(&temp).expect("temp dir");
    let quadlet_dir = temp.join("quadlets").join("core-ops");
    let systemd_dir = temp.join("systemd");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");
    fs::create_dir_all(&systemd_dir).expect("systemd dir");
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd_dir);
    let _guard = EnvGuard;

    let target_root = temp.join("target");
    fs::create_dir_all(&target_root).expect("target root");
    let link_path = temp.join("mnt/immich");
    fs::create_dir_all(link_path.parent().expect("parent")).expect("link parent");
    symlink(&target_root, &link_path).expect("symlink mountpoint");

    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![Workload {
            name: "var-lib-immich".to_string(),
            quadlet_type: QuadletType::Mount,
            quadlet_contents: format!("[Mount]\nWhere={}\n", link_path.display()),
            systemd_unit_name: "var-lib-immich.mount".to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        }],
        mount_declarations: vec![MountDeclaration {
            id: "immich".to_string(),
            target_path: link_path.to_string_lossy().to_string(),
            source: "nas:/media".to_string(),
            fstype: "nfs".to_string(),
            mount_options: vec!["rw".to_string()],
            network_backed: true,
            automount: false,
            verification_mode: MountVerificationMode::UnitAndPath,
            prepared_path: Some(core_ops::core::types::PreparedTargetPath {
                path: link_path.to_string_lossy().to_string(),
                create_if_missing: true,
            }),
        }],
        mount_dependencies: Vec::new(),
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };
    let plan = ReconciliationPlan {
        plan_id: "plan:test".to_string(),
        desired_revision_id: "rev".to_string(),
        observed_revision_id: None,
        actions: vec![
            action(
                PlanActionType::PreparePath,
                link_path.to_string_lossy().as_ref(),
            ),
            action(PlanActionType::WriteQuadlet, "var-lib-immich.mount"),
        ],
        safety_checks: Vec::new(),
        expected_outcomes: Vec::new(),
    };

    apply_plan_with_desired(&plan, &desired, &quadlet_dir, false).expect("apply");

    assert!(link_path.is_dir());
    assert!(systemd_dir.join("var-lib-immich.mount").exists());
}

#[test]
fn apply_accepts_existing_directory_mountpoint_without_mutating_it() {
    let _env_lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = std::env::temp_dir().join(format!(
        "core_ops_mount_existing_dir_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    fs::create_dir_all(&temp).expect("temp dir");
    let quadlet_dir = temp.join("quadlets").join("core-ops");
    let systemd_dir = temp.join("systemd");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");
    fs::create_dir_all(&systemd_dir).expect("systemd dir");
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd_dir);
    let _guard = EnvGuard;

    let mountpoint = temp.join("var/lib/immich");
    fs::create_dir_all(&mountpoint).expect("mountpoint dir");

    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![Workload {
            name: "var-lib-immich".to_string(),
            quadlet_type: QuadletType::Mount,
            quadlet_contents: format!("[Mount]\nWhere={}\n", mountpoint.display()),
            systemd_unit_name: "var-lib-immich.mount".to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        }],
        mount_declarations: vec![MountDeclaration {
            id: "immich".to_string(),
            target_path: mountpoint.to_string_lossy().to_string(),
            source: "nas:/media".to_string(),
            fstype: "nfs".to_string(),
            mount_options: vec!["rw".to_string()],
            network_backed: true,
            automount: false,
            verification_mode: MountVerificationMode::UnitAndPath,
            prepared_path: Some(core_ops::core::types::PreparedTargetPath {
                path: mountpoint.to_string_lossy().to_string(),
                create_if_missing: true,
            }),
        }],
        mount_dependencies: Vec::new(),
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };
    let plan = ReconciliationPlan {
        plan_id: "plan:test".to_string(),
        desired_revision_id: "rev".to_string(),
        observed_revision_id: None,
        actions: vec![
            action(
                PlanActionType::PreparePath,
                mountpoint.to_string_lossy().as_ref(),
            ),
            action(PlanActionType::WriteQuadlet, "var-lib-immich.mount"),
        ],
        safety_checks: Vec::new(),
        expected_outcomes: Vec::new(),
    };

    apply_plan_with_desired(&plan, &desired, &quadlet_dir, false).expect("apply");

    assert!(mountpoint.is_dir());
    assert!(systemd_dir.join("var-lib-immich.mount").exists());
}

#[test]
fn apply_skips_prepare_for_existing_managed_mount_units() {
    let _env_lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let temp = std::env::temp_dir().join(format!(
        "core_ops_mount_skip_prepare_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    fs::create_dir_all(&temp).expect("temp dir");
    let quadlet_dir = temp.join("quadlets").join("core-ops");
    let systemd_dir = temp.join("systemd");
    fs::create_dir_all(&quadlet_dir).expect("quadlet dir");
    fs::create_dir_all(&systemd_dir).expect("systemd dir");
    std::env::set_var("CORE_OPS_SYSTEMD_UNIT_DIR", &systemd_dir);
    let _guard = EnvGuard;

    let mountpoint = temp.join("var/lib/immich");
    let mount_unit = systemd_dir.join("var-lib-immich.mount");
    fs::write(&mount_unit, "[Mount]\nWhere=/old/path\n").expect("seed old mount unit");
    let old_contents = fs::read_to_string(&mount_unit).expect("read old mount unit");

    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![Workload {
            name: "var-lib-immich".to_string(),
            quadlet_type: QuadletType::Mount,
            quadlet_contents: format!("[Mount]\nWhere={}\n", mountpoint.display()),
            systemd_unit_name: "var-lib-immich.mount".to_string(),
            enabled_state: EnabledState::Enabled,
            restart_policy: RestartPolicy::Always,
        }],
        mount_declarations: vec![MountDeclaration {
            id: "immich".to_string(),
            target_path: mountpoint.to_string_lossy().to_string(),
            source: "nas:/media".to_string(),
            fstype: "nfs".to_string(),
            mount_options: vec!["rw".to_string()],
            network_backed: true,
            automount: false,
            verification_mode: MountVerificationMode::UnitAndPath,
            prepared_path: Some(core_ops::core::types::PreparedTargetPath {
                path: mountpoint.to_string_lossy().to_string(),
                create_if_missing: true,
            }),
        }],
        mount_dependencies: Vec::new(),
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };
    let plan = ReconciliationPlan {
        plan_id: "plan:test".to_string(),
        desired_revision_id: "rev".to_string(),
        observed_revision_id: None,
        actions: vec![
            action(
                PlanActionType::PreparePath,
                mountpoint.to_string_lossy().as_ref(),
            ),
            action(PlanActionType::WriteQuadlet, "var-lib-immich.mount"),
        ],
        safety_checks: Vec::new(),
        expected_outcomes: Vec::new(),
    };

    apply_plan_with_desired(&plan, &desired, &quadlet_dir, false).expect("apply");

    assert_ne!(
        fs::read_to_string(&mount_unit).expect("read rewritten mount unit"),
        old_contents
    );
}

fn action(action_type: PlanActionType, target: &str) -> PlanAction {
    PlanAction {
        action_type,
        target: target.to_string(),
        preconditions: Vec::new(),
        postconditions: Vec::new(),
    }
}

fn write_systemctl_stub(dir: &Path, log_path: &Path) {
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> \"{}\"\nexit 0\n",
        log_path.display()
    );
    let path = dir.join("systemctl");
    fs::write(&path, script).expect("write systemctl stub");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&path).expect("metadata").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).expect("chmod");
    }
}

struct EnvGuard;

impl Drop for EnvGuard {
    fn drop(&mut self) {
        std::env::remove_var("CORE_OPS_SYSTEMD_UNIT_DIR");
    }
}

struct PathGuard(String);

impl Drop for PathGuard {
    fn drop(&mut self) {
        std::env::set_var("PATH", &self.0);
    }
}
