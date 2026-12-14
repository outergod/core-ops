use std::fs;
use std::path::{Path, PathBuf};

use core_ops::cli::report::format_plan_report;
use core_ops::core::planner::{plan, plan_mount_units};
use core_ops::core::types::{
    Boundaries, BoundaryScope, DesiredState, EnabledState, Invariant, MountDeclaration,
    MountDependency, MountVerificationMode, ObservedState, PathDependencyMode, QuadletType,
    RestartPolicy, UnitDependencyMode, Workload,
};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mount_management")
}

fn read_scenario(name: &str) -> String {
    fs::read_to_string(fixture_dir().join(name).join("scenario.yaml"))
        .expect("read mount management scenario")
}

#[test]
fn mount_management_fixture_scenarios_exist() {
    let dir = fixture_dir();
    assert!(dir.join("README.md").exists());
    assert!(dir.join("normal-nfs/scenario.yaml").exists());
    assert!(dir.join("normal-nfs/var-lib-immich-media.mount").exists());
    assert!(dir.join("network-automount/scenario.yaml").exists());
    assert!(dir
        .join("network-automount/srv-immich-media.mount")
        .exists());
    assert!(dir
        .join("network-automount/srv-immich-media.automount")
        .exists());
    assert!(dir.join("invalid-definition/scenario.yaml").exists());
    assert!(dir.join("busy-removal/scenario.yaml").exists());
}

#[test]
fn contract_fixture_covers_normal_and_automount_dependency_semantics() {
    let normal = read_scenario("normal-nfs");
    let automount = read_scenario("network-automount");
    let normal_mount =
        fs::read_to_string(fixture_dir().join("normal-nfs/var-lib-immich-media.mount"))
            .expect("read normal mount fixture");
    let automount_mount =
        fs::read_to_string(fixture_dir().join("network-automount/srv-immich-media.mount"))
            .expect("read automount mount fixture");
    let automount_unit =
        fs::read_to_string(fixture_dir().join("network-automount/srv-immich-media.automount"))
            .expect("read automount fixture");

    assert!(normal.contains("named-mount-declaration"));
    assert!(normal.contains("requires-mounts-for"));
    assert!(automount.contains("automount-enabled"));
    assert!(automount.contains("explicit-unit-dependencies"));
    assert!(automount.contains("path-based-dependencies"));
    assert!(normal_mount.contains("[X-CoreOps]"));
    assert!(automount_mount.contains("CreateMountpoint=true"));
    assert!(!automount_unit.contains("[X-CoreOps]"));
    assert!(automount_unit.contains("[Automount]"));
}

#[test]
fn plan_includes_mount_units_dependency_semantics_and_prepare_path_actions() {
    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![
            Workload {
                name: "immich".to_string(),
                quadlet_type: QuadletType::Container,
                quadlet_contents: "[Container]\nImage=immich\n\n# mount-dependencies: core-ops\n[Unit]\nRequiresMountsFor=/var/lib/immich/media\nAfter=var-lib-immich-media.mount\nRequires=var-lib-immich-media.mount\n".to_string(),
                systemd_unit_name: "immich.container".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
            Workload {
                name: "var-lib-immich-media".to_string(),
                quadlet_type: QuadletType::Mount,
                quadlet_contents: "[Mount]\nWhere=/var/lib/immich/media\n".to_string(),
                systemd_unit_name: "var-lib-immich-media.mount".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
        ],
        mount_declarations: vec![MountDeclaration {
            id: "var-lib-immich-media".to_string(),
            target_path: "/var/lib/immich/media".to_string(),
            source: "nas:/media".to_string(),
            fstype: "nfs".to_string(),
            mount_options: vec!["rw".to_string()],
            network_backed: true,
            automount: false,
            verification_mode: MountVerificationMode::UnitAndPath,
            prepared_path: Some(core_ops::core::types::PreparedTargetPath {
                path: "/var/lib/immich/media".to_string(),
                create_if_missing: true,
            }),
        }],
        mount_dependencies: vec![MountDependency {
            service_name: "immich".to_string(),
            mount_ids: vec!["var-lib-immich-media".to_string()],
            consumed_paths: vec!["/var/lib/immich/media".to_string()],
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
    let observed = ObservedState {
        observed_revision_id: Some("obs".to_string()),
        units: Vec::new(),
        workloads: Vec::new(),
        template_instances: Default::default(),
        last_reconcile_id: None,
        host_info: None,
        foreign: Default::default(),
    };

    let plan = plan(&desired, &observed).expect("plan");
    let report = format_plan_report(
        &plan,
        &core_ops::core::diff::diff_workloads(&desired.workloads, &observed.workloads),
    );

    assert!(desired.workloads[0]
        .quadlet_contents
        .contains("RequiresMountsFor=/var/lib/immich/media"));
    assert!(desired.workloads[0]
        .quadlet_contents
        .contains("After=var-lib-immich-media.mount"));
    assert!(report.contains("PreparePath: /var/lib/immich/media"));
    assert!(report.contains("WriteUnit: var-lib-immich-media.mount"));
}

#[test]
fn plan_includes_automount_units_and_explicit_dependency_semantics() {
    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![
            Workload {
                name: "immich".to_string(),
                quadlet_type: QuadletType::Container,
                quadlet_contents: "[Container]\nImage=immich\n\n# mount-dependencies: core-ops\n[Unit]\nRequiresMountsFor=/srv/immich/media\nAfter=srv-immich-media.automount srv-immich-media.mount\nRequires=srv-immich-media.automount srv-immich-media.mount\n".to_string(),
                systemd_unit_name: "immich.container".to_string(),
                enabled_state: EnabledState::Enabled,
                restart_policy: RestartPolicy::Always,
            },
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
        ],
        mount_declarations: vec![MountDeclaration {
            id: "srv-immich-media".to_string(),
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
            mount_ids: vec!["srv-immich-media".to_string()],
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
    let observed = ObservedState {
        observed_revision_id: Some("obs".to_string()),
        units: Vec::new(),
        workloads: Vec::new(),
        template_instances: Default::default(),
        last_reconcile_id: None,
        host_info: None,
        foreign: Default::default(),
    };

    let plan = plan(&desired, &observed).expect("plan");
    let report = format_plan_report(
        &plan,
        &core_ops::core::diff::diff_workloads(&desired.workloads, &observed.workloads),
    );

    assert!(desired.workloads[0]
        .quadlet_contents
        .contains("After=srv-immich-media.automount srv-immich-media.mount"));
    assert!(report.contains("WriteUnit: srv-immich-media.automount"));
    assert!(report.contains("StartUnit: srv-immich-media.automount"));
    assert!(!report.contains("StartUnit: srv-immich-media.mount"));
}

#[test]
fn mount_contract_examples_match_generated_dependency_and_removal_behavior() {
    let contract = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("specs/005-native-mount-management/contracts/mount-declaration.md");
    let contents = fs::read_to_string(contract).expect("read contract");
    let declaration = MountDeclaration {
        id: "srv-immich-media".to_string(),
        target_path: "/srv/immich/media".to_string(),
        source: "nas:/media".to_string(),
        fstype: "nfs".to_string(),
        mount_options: vec!["rw".to_string()],
        network_backed: true,
        automount: true,
        verification_mode: MountVerificationMode::UnitAndPath,
        prepared_path: None,
    };
    let dependency = MountDependency {
        service_name: "immich".to_string(),
        mount_ids: vec!["srv-immich-media".to_string()],
        consumed_paths: vec!["/srv/immich/media".to_string()],
        path_dependency_mode: PathDependencyMode::RequiresMountsFor,
        unit_dependency_mode: UnitDependencyMode::AfterAndRequires,
    };

    let generated = plan_mount_units(&declaration, &[dependency]);

    assert!(contents.contains("RequiresMountsFor="));
    assert!(contents.contains("After="));
    assert!(contents.contains("Requires="));
    assert_eq!(
        generated.service_dependency_edits[0].requires_mounts_for,
        vec!["/srv/immich/media".to_string()]
    );
    assert_eq!(
        generated.service_dependency_edits[0].after_units,
        vec![
            "srv-immich-media.automount".to_string(),
            "srv-immich-media.mount".to_string()
        ]
    );
    assert_eq!(
        generated.removal_candidates,
        vec![
            "srv-immich-media.automount".to_string(),
            "srv-immich-media.mount".to_string()
        ]
    );
}

#[test]
fn mount_removal_contract_matches_busy_removal_rules() {
    let contract = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("specs/005-native-mount-management/contracts/mount-removal.md");
    let contents = fs::read_to_string(contract).expect("read removal contract");

    assert!(contents.contains("stop those dependent managed services first"));
    assert!(contents.contains("If the mount remains busy, reconciliation MUST fail explicitly"));
    assert!(contents.contains("remove them coherently"));
}
