use std::collections::BTreeMap;

use core_ops::core::planner::{
    direct_and_transitive_prerequisite_refs, managed_object_ref, plan,
    plan_deterministic_reconciliation, plan_deterministic_reconciliation_with_runtime,
    plan_mount_units,
};
use core_ops::core::types::{
    Boundaries, BoundaryScope, DesiredState, DeterministicActionClass, EnabledState, Invariant,
    ManagedObjectKind, MountDeclaration, MountDependency, MountVerificationMode,
    NormalizedManagedObject, NormalizedSnapshot, ObservedState, PathDependencyMode, QuadletType,
    RestartPolicy, UnitDependencyMode, VerificationResult, VerificationStatus, Workload,
};
use core_ops::core::unit::{apply_service_mount_dependencies, render_mount_unit};

fn workload(name: &str) -> Workload {
    workload_with_type(name, QuadletType::Container)
}

fn workload_with_type(name: &str, quadlet_type: QuadletType) -> Workload {
    let extension = match quadlet_type {
        QuadletType::Container => "container",
        QuadletType::Socket => "socket",
        QuadletType::SocketDropIn => "socket-dropin",
        QuadletType::ConfigFile => "config",
        QuadletType::Mount => "mount",
        QuadletType::Automount => "automount",
        QuadletType::Volume => "volume",
        QuadletType::Pod => "pod",
        QuadletType::Network => "network",
        QuadletType::Timer => "timer",
        QuadletType::Target => "target",
        QuadletType::Path => "path",
        QuadletType::Service => "service",
    };
    Workload {
        name: name.to_string(),
        quadlet_type,
        quadlet_contents: "[Quadlet]".to_string(),
        systemd_unit_name: format!("{name}.{extension}"),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

fn desired_state(workloads: Vec<Workload>) -> DesiredState {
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

fn observed_state(workloads: Vec<Workload>) -> ObservedState {
    ObservedState {
        observed_revision_id: Some("obs".to_string()),
        units: Vec::new(),
        workloads,
        template_instances: Default::default(),
        last_reconcile_id: None,
        host_info: None,
        foreign: Default::default(),
    }
}

fn socket_dropin_workload(name: &str) -> Workload {
    Workload {
        name: name.to_string(),
        quadlet_type: QuadletType::SocketDropIn,
        quadlet_contents: "[Socket]".to_string(),
        systemd_unit_name: name.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

#[test]
fn plan_is_deterministic_by_name_order() {
    let desired = desired_state(vec![workload("beta"), workload("alpha")]);
    let observed = observed_state(Vec::new());

    let plan = plan(&desired, &observed).expect("plan should succeed");

    let targets: Vec<String> = plan.actions.iter().map(|a| a.target.clone()).collect();

    let alpha_prefix = [
        "alpha.container".to_string(),
        "alpha.container".to_string(),
        "alpha.container".to_string(),
    ];
    assert_eq!(&targets[..3], &alpha_prefix[..]);
}

#[test]
fn plan_has_no_actions_when_states_match() {
    let workloads = vec![workload("alpha")];
    let desired = desired_state(workloads.clone());
    let observed = observed_state(workloads);

    let plan = plan(&desired, &observed).expect("plan should succeed");

    assert!(plan.actions.is_empty());
}

#[test]
fn plan_orders_actions_by_quadlet_type() {
    let desired = desired_state(vec![
        workload_with_type("socket", QuadletType::Socket),
        workload_with_type("container", QuadletType::Container),
        workload_with_type("network", QuadletType::Network),
        workload_with_type("volume", QuadletType::Volume),
    ]);
    let observed = observed_state(Vec::new());

    let plan = plan(&desired, &observed).expect("plan should succeed");
    let targets: Vec<String> = plan.actions.iter().map(|a| a.target.clone()).collect();

    let volume_prefix = ["volume.volume".to_string(), "volume.volume".to_string()];
    let container_prefix = [
        "container.container".to_string(),
        "container.container".to_string(),
        "container.container".to_string(),
    ];
    let network_prefix = [
        "network.network".to_string(),
        "network.network".to_string(),
        "network.network".to_string(),
    ];
    let socket_prefix = [
        "socket.socket".to_string(),
        "socket.socket".to_string(),
        "socket.socket".to_string(),
    ];

    assert_eq!(&targets[..2], &volume_prefix[..]);
    assert_eq!(&targets[2..5], &network_prefix[..]);
    assert_eq!(&targets[5..8], &container_prefix[..]);
    assert_eq!(&targets[8..11], &socket_prefix[..]);
}

#[test]
fn plan_restarts_socket_when_socket_dropin_removed() {
    let desired = desired_state(Vec::new());
    let observed = observed_state(vec![socket_dropin_workload("alpha.socket.d/10-host.conf")]);

    let plan = plan(&desired, &observed).expect("plan should succeed");

    let actions: Vec<_> = plan
        .actions
        .iter()
        .map(|a| (a.action_type.clone(), a.target.as_str()))
        .collect();
    assert!(actions.iter().any(|(action, target)| {
        *action == core_ops::core::types::PlanActionType::RemoveQuadlet
            && *target == "alpha.socket.d/10-host.conf"
    }));
    assert!(actions.iter().any(|(action, target)| {
        *action == core_ops::core::types::PlanActionType::ReloadSystemd
            && *target == "alpha.socket.d/10-host.conf"
    }));
    assert!(actions.iter().any(|(action, target)| {
        *action == core_ops::core::types::PlanActionType::RestartUnit && *target == "alpha.socket"
    }));
}

#[test]
fn mount_planning_expands_path_and_explicit_unit_dependencies() {
    let declaration = MountDeclaration {
        id: "immich-media".to_string(),
        target_path: "/var/lib/immich/media".to_string(),
        source: "nas:/volume1/media".to_string(),
        fstype: "nfs".to_string(),
        mount_options: vec!["rw".to_string()],
        network_backed: true,
        automount: true,
        verification_mode: MountVerificationMode::UnitAndPath,
        prepared_path: None,
    };
    let dependencies = vec![MountDependency {
        service_name: "immich".to_string(),
        mount_ids: vec!["immich-media".to_string()],
        consumed_paths: vec!["/var/lib/immich/media".to_string()],
        path_dependency_mode: PathDependencyMode::RequiresMountsFor,
        unit_dependency_mode: UnitDependencyMode::AfterAndRequires,
    }];

    let planned = plan_mount_units(&declaration, &dependencies);

    assert_eq!(planned.mount_unit_name, "var-lib-immich-media.mount");
    assert_eq!(
        planned.automount_unit_name.as_deref(),
        Some("var-lib-immich-media.automount")
    );
    assert_eq!(
        planned.service_dependency_edits[0].requires_mounts_for,
        vec!["/var/lib/immich/media".to_string()]
    );
    assert_eq!(
        planned.service_dependency_edits[0].after_units,
        vec![
            "var-lib-immich-media.automount".to_string(),
            "var-lib-immich-media.mount".to_string()
        ]
    );
    assert_eq!(
        planned.removal_candidates,
        vec![
            "var-lib-immich-media.automount".to_string(),
            "var-lib-immich-media.mount".to_string()
        ]
    );

    let rendered = render_mount_unit(&declaration);
    assert_eq!(rendered.0, "var-lib-immich-media.mount");
    let service_contents = apply_service_mount_dependencies(
        "[Unit]\nDescription=Immich\n",
        &planned.service_dependency_edits[0],
    );
    assert!(service_contents.contains("RequiresMountsFor=/var/lib/immich/media"));
    assert!(service_contents
        .contains("After=var-lib-immich-media.automount var-lib-immich-media.mount"));
}

fn normalized_object(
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
            .collect::<BTreeMap<_, _>>(),
        dependency_refs: dependency_refs
            .iter()
            .map(|value| value.to_string())
            .collect(),
    }
}

#[test]
fn deterministic_planner_orders_objects_by_dependency_graph() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service")],
                &["config:/etc/alpha/env", "var-lib-alpha.mount"],
            ),
            normalized_object(
                "config:/etc/alpha/env",
                ManagedObjectKind::RenderedArtifact,
                &[("path", "/etc/alpha/env")],
                &[],
            ),
            normalized_object(
                "var-lib-alpha.mount",
                ManagedObjectKind::Mount,
                &[("unit", "var-lib-alpha.mount")],
                &[],
            ),
        ],
    };
    let actual = desired.clone();
    let applied = desired.clone();

    let plan = plan_deterministic_reconciliation(&desired, Some(&applied), &actual)
        .expect("deterministic plan");
    let ordered: Vec<&str> = plan
        .actions
        .iter()
        .map(|action| action.object_id.as_str())
        .collect();

    assert_eq!(
        ordered,
        vec![
            "config:/etc/alpha/env",
            "var-lib-alpha.mount",
            "alpha.service"
        ]
    );
}

#[test]
fn canonical_object_identity_and_dependency_depth_are_derived_consistently() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "config:/etc/alpha/base",
                ManagedObjectKind::RenderedArtifact,
                &[("path", "/etc/alpha/base")],
                &[],
            ),
            normalized_object(
                "config:/etc/alpha/env",
                ManagedObjectKind::RenderedArtifact,
                &[("path", "/etc/alpha/env")],
                &["config:/etc/alpha/base"],
            ),
            normalized_object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service"), ("image", "ghcr.io/example:v2")],
                &["config:/etc/alpha/env"],
            ),
        ],
    };
    let actual = desired.clone();
    let result = plan_deterministic_reconciliation(&desired, Some(&desired), &actual)
        .expect("deterministic plan");

    let object_ref = managed_object_ref("alpha.service", &ManagedObjectKind::GeneratedUnit);
    let (direct, transitive) =
        direct_and_transitive_prerequisite_refs(&result.graph, "alpha.service");

    assert_eq!(object_ref.display_id, "service/alpha.service");
    assert_eq!(direct.len(), 1);
    assert_eq!(direct[0].display_id, "config/etc/alpha/env");
    assert_eq!(transitive.len(), 1);
    assert_eq!(transitive[0].display_id, "config/etc/alpha/base");
}

#[test]
fn deterministic_planner_classifies_create_update_delete_and_blocked_actions() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service"), ("image", "stable")],
                &[],
            ),
            normalized_object(
                "beta.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "beta.service"), ("image", "stable")],
                &[],
            ),
            normalized_object(
                "gamma.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "gamma.service")],
                &["missing.dependency"],
            ),
        ],
    };
    let applied = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service"), ("image", "stable")],
                &[],
            ),
            normalized_object(
                "beta.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "beta.service"), ("image", "stable")],
                &[],
            ),
            normalized_object(
                "obsolete.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "obsolete.service")],
                &[],
            ),
        ],
    };
    let actual = NormalizedSnapshot {
        revision_id: Some("obs-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service"), ("image", "debug")],
                &[],
            ),
            normalized_object(
                "obsolete.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "obsolete.service")],
                &[],
            ),
        ],
    };

    let plan = plan_deterministic_reconciliation(&desired, Some(&applied), &actual)
        .expect("deterministic plan");
    let classifications: Vec<(&str, DeterministicActionClass)> = plan
        .actions
        .iter()
        .map(|action| (action.object_id.as_str(), action.classification.clone()))
        .collect();

    assert!(classifications.contains(&("alpha.service", DeterministicActionClass::Update)));
    assert!(classifications.contains(&("beta.service", DeterministicActionClass::Create)));
    assert!(classifications.contains(&("gamma.service", DeterministicActionClass::Blocked)));
    assert!(classifications.contains(&("obsolete.service", DeterministicActionClass::Delete)));
}

#[test]
fn deterministic_planner_rejects_semantic_dependency_cycles() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-3".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service")],
                &["beta.service"],
            ),
            normalized_object(
                "beta.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "beta.service")],
                &["alpha.service"],
            ),
        ],
    };
    let actual = NormalizedSnapshot {
        revision_id: Some("obs-3".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: Vec::new(),
    };

    let err = plan_deterministic_reconciliation(&desired, None, &actual)
        .expect_err("cycle must fail planning");

    assert_eq!(err.class, core_ops::core::types::FailureClass::Validation);
    assert!(err.message.contains("semantic dependency cycle"));
}

#[test]
fn deterministic_planner_deletes_in_reverse_dependency_order() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-4".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: Vec::new(),
    };
    let actual = NormalizedSnapshot {
        revision_id: Some("obs-4".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "config:/etc/alpha/env",
                ManagedObjectKind::RenderedArtifact,
                &[("path", "/etc/alpha/env")],
                &[],
            ),
            normalized_object(
                "alpha.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "alpha.service")],
                &["config:/etc/alpha/env"],
            ),
        ],
    };

    let plan =
        plan_deterministic_reconciliation(&desired, None, &actual).expect("deterministic plan");
    let delete_ids: Vec<&str> = plan
        .actions
        .iter()
        .filter(|action| action.classification == DeterministicActionClass::Delete)
        .map(|action| action.object_id.as_str())
        .collect();

    assert_eq!(delete_ids, vec!["alpha.service", "config:/etc/alpha/env"]);
}

#[test]
fn deterministic_planner_uses_restart_for_dependency_driven_reactivation() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "config:/etc/app.env",
                ManagedObjectKind::RenderedArtifact,
                &[("contents", "DB_HOST=new")],
                &[],
            ),
            normalized_object(
                "app.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "app.service"), ("image", "stable")],
                &["config:/etc/app.env"],
            ),
        ],
    };
    let applied = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "config:/etc/app.env",
                ManagedObjectKind::RenderedArtifact,
                &[("contents", "DB_HOST=old")],
                &[],
            ),
            normalized_object(
                "app.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "app.service"), ("image", "stable")],
                &["config:/etc/app.env"],
            ),
        ],
    };
    let actual = NormalizedSnapshot {
        revision_id: Some("obs-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                "config:/etc/app.env",
                ManagedObjectKind::RenderedArtifact,
                &[("contents", "DB_HOST=old")],
                &[],
            ),
            normalized_object(
                "app.service",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "app.service"), ("image", "stable")],
                &["config:/etc/app.env"],
            ),
        ],
    };

    let plan = plan_deterministic_reconciliation(&desired, Some(&applied), &actual)
        .expect("deterministic plan");
    let actions = plan
        .actions
        .iter()
        .map(|action| {
            (
                action.object_id.as_str(),
                action.classification.clone(),
                action.reason.clone(),
            )
        })
        .collect::<Vec<_>>();

    assert!(actions.iter().any(|(object_id, classification, _)| {
        *object_id == "config:/etc/app.env" && *classification == DeterministicActionClass::Update
    }));
    assert!(actions.iter().any(|(object_id, classification, reason)| {
        *object_id == "app.service"
            && *classification == DeterministicActionClass::Restart
            && reason.contains("config:/etc/app.env changed")
    }));
}

#[test]
fn deterministic_planner_uses_recover_for_runtime_variance_without_declarative_drift() {
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![normalized_object(
            "app.service",
            ManagedObjectKind::GeneratedUnit,
            &[("unit", "app.service"), ("image", "stable")],
            &[],
        )],
    };
    let applied = desired.clone();
    let actual = desired.clone();
    let verification_results = vec![VerificationResult {
        target: "app.service".to_string(),
        status: VerificationStatus::Failure,
        details: Some("unit not active: failed".to_string()),
    }];

    let plan = plan_deterministic_reconciliation_with_runtime(
        &desired,
        Some(&applied),
        &actual,
        &verification_results,
    )
    .expect("deterministic plan");
    let action = plan
        .actions
        .iter()
        .find(|action| action.object_id == "app.service")
        .unwrap();

    assert_eq!(action.classification, DeterministicActionClass::Recover);
    assert!(action.reason.contains("runtime reconciliation required"));
    assert!(plan.drift_records.iter().any(|record| {
        record.object_id == "app.service"
            && record.category == core_ops::core::types::DriftCategory::RuntimeVariance
    }));
}

#[test]
fn deterministic_planner_classifies_restart_when_config_dependency_is_removed() {
    // When a config file that a workload depends on is removed from desired,
    // the workload must be classified Restart (not NoOp). The desired
    // dependency_refs omit the removed path because managed_config_paths no
    // longer includes it, but the desired quadlet contents still contain an
    // EnvironmentFile= reference — the authoritative evidence the planner uses.
    let config_path = "/etc/runner/env";
    let quadlet_contents =
        "[Container]\nImage=docker.io/example/app:v1\nEnvironmentFile=/etc/runner/env\n";

    // Desired: container only — config file has been removed from managed_config_paths,
    // but the quadlet still references it via EnvironmentFile=.
    // dependency_refs is empty because managed_config_paths no longer lists config_path.
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![normalized_object(
            "app.container",
            ManagedObjectKind::GeneratedUnit,
            &[("unit", "app.container"), ("contents", quadlet_contents)],
            &[], // config removed from managed_config_paths → no dep ref in desired
        )],
    };
    // Applied: both config file and container present; container depends on config.
    let applied = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                config_path,
                ManagedObjectKind::RenderedArtifact,
                &[("target_path", config_path)],
                &[],
            ),
            normalized_object(
                "app.container",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "app.container")],
                &[config_path], // dep recorded at last-apply time
            ),
        ],
    };
    // Actual: config file still present on disk; workload material_fields match
    // desired (container itself unchanged) so classification is NoOp until the
    // config-delete restart pass promotes it to Restart.
    // dependency_refs are empty because they're re-derived from the current desired
    // state (managed_config_paths no longer includes config_path).
    let actual = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                config_path,
                ManagedObjectKind::RenderedArtifact,
                &[("target_path", config_path)],
                &[],
            ),
            normalized_object(
                "app.container",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "app.container"), ("contents", quadlet_contents)],
                &[], // same as desired — derived from current managed_config_paths
            ),
        ],
    };

    let plan = plan_deterministic_reconciliation(&desired, Some(&applied), &actual)
        .expect("deterministic plan");

    let app_action = plan
        .actions
        .iter()
        .find(|a| a.object_id == "app.container")
        .expect("app.container action present");

    assert_eq!(
        app_action.classification,
        DeterministicActionClass::Restart,
        "workload must be Restart when its config dependency is deleted, got {:?}",
        app_action.classification
    );
    assert!(
        app_action.reason.contains(config_path),
        "reason must reference the deleted config path"
    );
}

#[test]
fn deterministic_planner_classifies_restart_when_config_dependency_is_removed_without_baseline() {
    // Same scenario as the previous test but with last_applied = None (first reconcile
    // after state reset). applied_map is empty, so the pass must fall back to scanning
    // the actual workload's raw quadlet contents for EnvironmentFile= references.
    let config_path = "/etc/runner/env";

    let quadlet_contents = "[Container]\nImage=docker.io/example/app:v1\nEnvironmentFile=/etc/runner/env\n";

    // Desired: container only — config file removed, no managed_config_paths entry.
    // Material fields match actual (container itself unchanged) so classification is
    // NoOp until the config-delete restart pass promotes it to Restart.
    // dependency_refs is empty because managed_config_paths no longer includes the path.
    let desired = NormalizedSnapshot {
        revision_id: Some("rev-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![normalized_object(
            "app.container",
            ManagedObjectKind::GeneratedUnit,
            &[("unit", "app.container"), ("contents", quadlet_contents)],
            &[],
        )],
    };
    // Actual: config file still on disk; workload quadlet contents reference it via
    // EnvironmentFile= but dependency_refs is empty (derived from current desired).
    let actual = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                config_path,
                ManagedObjectKind::RenderedArtifact,
                &[("target_path", config_path)],
                &[],
            ),
            normalized_object(
                "app.container",
                ManagedObjectKind::GeneratedUnit,
                // Same contents as desired so the container itself is NoOp —
                // only the config deletion should trigger the Restart classification.
                // The EnvironmentFile= line is the fallback evidence used when
                // no applied snapshot exists (dependency_refs is empty).
                &[("unit", "app.container"), ("contents", quadlet_contents)],
                &[], // dependency_refs empty — current desired has no managed_config_paths
            ),
        ],
    };

    // No baseline — first reconcile after state reset.
    let plan = plan_deterministic_reconciliation(&desired, None, &actual)
        .expect("deterministic plan");

    let app_action = plan
        .actions
        .iter()
        .find(|a| a.object_id == "app.container")
        .expect("app.container action present");

    assert_eq!(
        app_action.classification,
        DeterministicActionClass::Restart,
        "workload must be Restart when its config dep is deleted and no baseline exists, got {:?}",
        app_action.classification
    );
    assert!(
        app_action.reason.contains(config_path),
        "reason must reference the deleted config path"
    );
}

#[test]
fn config_delete_restart_matches_volume_source_with_leading_whitespace() {
    // Volume= values with leading whitespace after the '=' must still trigger
    // a Restart when the referenced config path is deleted. directive_value
    // (used by the executable planner) trims before comparing, so the
    // deterministic helper must do the same to avoid plan/apply divergence.
    let config_path = "/etc/app/config";
    // Note the space between '=' and the source path.
    let contents = "[Container]\nImage=example\nVolume= /etc/app/config:/cfg:Z\n";

    let desired = NormalizedSnapshot {
        revision_id: Some("rev-2".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![normalized_object(
            "app.container",
            ManagedObjectKind::GeneratedUnit,
            &[("unit", "app.container"), ("contents", contents)],
            &[],
        )],
    };
    let actual = NormalizedSnapshot {
        revision_id: Some("rev-1".to_string()),
        scope_id: "host:alpha".to_string(),
        objects: vec![
            normalized_object(
                config_path,
                ManagedObjectKind::RenderedArtifact,
                &[("target_path", config_path)],
                &[],
            ),
            normalized_object(
                "app.container",
                ManagedObjectKind::GeneratedUnit,
                &[("unit", "app.container"), ("contents", contents)],
                &[],
            ),
        ],
    };

    let plan = plan_deterministic_reconciliation(&desired, None, &actual)
        .expect("deterministic plan");

    let app_action = plan
        .actions
        .iter()
        .find(|a| a.object_id == "app.container")
        .expect("app.container action present");

    assert_eq!(
        app_action.classification,
        DeterministicActionClass::Restart,
        "Volume= source with leading whitespace must still trigger Restart, got {:?}",
        app_action.classification
    );
}

// ---- Template units (unit-activation) ----

use core_ops::core::planner::{plan_with_instance_restarts, template_instance_dispositions};
use core_ops::core::types::{
    ObservedUnit, PlanActionType, TemplateInstanceDisposition, TemplateInstanceNote,
    UnitActiveState,
};

const TEMPLATE: &str = "site-build@.container";
const INSTANCE: &str = "site-build@main.service";
const ENV: &str = "/etc/site-build/env";

fn file_workload(file_name: &str, quadlet_type: QuadletType, contents: &str) -> Workload {
    Workload {
        name: file_name
            .rsplit_once('.')
            .filter(|_| quadlet_type != QuadletType::ConfigFile)
            .map_or(file_name, |(stem, _)| stem)
            .to_string(),
        quadlet_type,
        quadlet_contents: contents.to_string(),
        systemd_unit_name: file_name.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

fn template(contents: &str) -> Workload {
    file_workload(TEMPLATE, QuadletType::Container, contents)
}

fn env_config(contents: &str) -> Workload {
    file_workload(ENV, QuadletType::ConfigFile, contents)
}

fn with_instances(mut observed: ObservedState, template: &str, units: &[&str]) -> ObservedState {
    observed.template_instances.insert(
        template.to_string(),
        units.iter().map(|unit| unit.to_string()).collect(),
    );
    observed
}

fn actions_of(plan: &core_ops::core::types::ReconciliationPlan) -> Vec<(PlanActionType, String)> {
    plan.actions
        .iter()
        .map(|action| (action.action_type.clone(), action.target.clone()))
        .collect()
}

fn activation_targets(plan: &core_ops::core::types::ReconciliationPlan) -> Vec<String> {
    plan.actions
        .iter()
        .filter(|action| {
            matches!(
                action.action_type,
                PlanActionType::StartUnit | PlanActionType::RestartUnit | PlanActionType::StopUnit
            )
        })
        .map(|action| action.target.clone())
        .collect()
}

#[test]
fn new_template_is_written_and_reloaded_only() {
    let desired = desired_state(vec![template("[Container]\nImage=a\n")]);
    let plan = plan(&desired, &observed_state(Vec::new())).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            (PlanActionType::WriteQuadlet, TEMPLATE.to_string()),
            (PlanActionType::ReloadSystemd, TEMPLATE.to_string()),
        ]
    );
}

#[test]
fn changed_template_is_rewritten_and_reloaded_only() {
    let desired = desired_state(vec![template("[Container]\nImage=b\n")]);
    let observed = observed_state(vec![template("[Container]\nImage=a\n")]);
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            (PlanActionType::WriteQuadlet, TEMPLATE.to_string()),
            (PlanActionType::ReloadSystemd, TEMPLATE.to_string()),
        ]
    );
}

#[test]
fn template_socket_never_activates_its_template_service() {
    let desired = desired_state(vec![
        file_workload("app@.socket", QuadletType::Socket, "[Socket]\nListenStream=1\n"),
        file_workload("app@.container", QuadletType::Container, "[Container]\nImage=a\n"),
        file_workload("app@.socket.d/10.conf", QuadletType::SocketDropIn, "[Socket]\n"),
    ]);
    let new_plan = plan(&desired, &observed_state(Vec::new())).expect("plan");
    assert!(activation_targets(&new_plan).is_empty(), "{:?}", actions_of(&new_plan));

    let changed = observed_state(vec![
        file_workload("app@.socket", QuadletType::Socket, "[Socket]\nListenStream=2\n"),
        file_workload("app@.container", QuadletType::Container, "[Container]\nImage=b\n"),
        file_workload("app@.socket.d/10.conf", QuadletType::SocketDropIn, "[Socket]\nX=1\n"),
    ]);
    let changed_plan = plan(&desired, &changed).expect("plan");
    assert!(
        activation_targets(&changed_plan).is_empty(),
        "{:?}",
        actions_of(&changed_plan)
    );
}

#[test]
fn config_consumed_by_a_template_never_restarts_the_template_unit() {
    let contents = format!("[Container]\nImage=a\nEnvironmentFile={ENV}\n");
    let mut desired = desired_state(vec![template(&contents), env_config("B=2\n")]);
    desired.managed_config_paths = vec![ENV.to_string()];
    let mut observed = observed_state(vec![template(&contents), env_config("B=1\n")]);
    // Even if a unit entry for the template existed, it must not be restarted.
    observed.units.push(ObservedUnit {
        unit_name: "site-build@.service".to_string(),
        active_state: UnitActiveState::Active,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    });
    let plan = plan(&desired, &observed).expect("plan");
    assert!(activation_targets(&plan).is_empty(), "{:?}", actions_of(&plan));
}

fn instance_note(disposition: TemplateInstanceDisposition) -> TemplateInstanceNote {
    TemplateInstanceNote {
        unit: INSTANCE.to_string(),
        disposition,
    }
}

#[test]
fn removed_template_stops_running_instances_before_removal() {
    let desired = desired_state(Vec::new());
    let observed = with_instances(
        observed_state(vec![template("[Container]\n")]),
        TEMPLATE,
        &[INSTANCE],
    );
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            (PlanActionType::StopUnit, INSTANCE.to_string()),
            (PlanActionType::RemoveQuadlet, TEMPLATE.to_string()),
            (PlanActionType::ReloadSystemd, TEMPLATE.to_string()),
        ]
    );
    assert_eq!(
        plan.actions[0].preconditions,
        vec![format!("template instance of {TEMPLATE}")]
    );
    assert_eq!(
        template_instance_dispositions(&desired, &observed, false)
            .get(TEMPLATE)
            .cloned(),
        Some(vec![instance_note(TemplateInstanceDisposition::Stop)])
    );
}

#[test]
fn removed_template_without_instances_has_no_stop() {
    let plan = plan(
        &desired_state(Vec::new()),
        &observed_state(vec![template("[Container]\n")]),
    )
    .expect("plan");
    assert!(activation_targets(&plan).is_empty(), "{:?}", actions_of(&plan));
}

#[test]
fn changed_template_restarts_instances_only_with_the_flag() {
    let desired = desired_state(vec![template("[Container]\nImage=b\n")]);
    let observed = with_instances(
        observed_state(vec![template("[Container]\nImage=a\n")]),
        TEMPLATE,
        &[INSTANCE],
    );

    let default_plan = plan(&desired, &observed).expect("plan");
    assert!(activation_targets(&default_plan).is_empty());
    assert_eq!(
        template_instance_dispositions(&desired, &observed, false)
            .get(TEMPLATE)
            .cloned(),
        Some(vec![instance_note(TemplateInstanceDisposition::KeepsOldDefinition)])
    );

    let restart_plan = plan_with_instance_restarts(&desired, &observed, true).expect("plan");
    assert_eq!(
        actions_of(&restart_plan),
        vec![
            (PlanActionType::WriteQuadlet, TEMPLATE.to_string()),
            (PlanActionType::ReloadSystemd, TEMPLATE.to_string()),
            (PlanActionType::RestartUnit, INSTANCE.to_string()),
        ]
    );
    assert_eq!(
        restart_plan.actions[2].preconditions,
        vec![format!("template instance of {TEMPLATE}")]
    );
}

#[test]
fn blocked_template_never_restarts_instances() {
    let desired = desired_state(vec![template("[Container]\nImage=b\n")]);
    let mut observed = with_instances(
        observed_state(vec![template("[Container]\nImage=a\n")]),
        TEMPLATE,
        &[INSTANCE],
    );
    observed.foreign.blocked.insert(
        TEMPLATE.to_string(),
        format!("shadowed by /etc/containers/systemd/{TEMPLATE}; rerun with --adopt"),
    );

    assert!(template_instance_dispositions(&desired, &observed, true).is_empty());
    let plan = plan_with_instance_restarts(&desired, &observed, true).expect("plan");
    assert!(actions_of(&plan).is_empty(), "{:?}", actions_of(&plan));
}

#[test]
fn unchanged_template_is_left_alone_with_the_flag() {
    let desired = desired_state(vec![template("[Container]\n")]);
    let observed = with_instances(
        observed_state(vec![template("[Container]\n")]),
        TEMPLATE,
        &[INSTANCE],
    );
    let plan = plan_with_instance_restarts(&desired, &observed, true).expect("plan");
    assert!(plan.actions.is_empty(), "{:?}", actions_of(&plan));
    assert!(template_instance_dispositions(&desired, &observed, true).is_empty());
}

#[test]
fn config_change_reaches_template_instances() {
    let contents = format!("[Container]\nImage=a\nEnvironmentFile={ENV}\n");
    let mut desired = desired_state(vec![template(&contents), env_config("B=2\n")]);
    desired.managed_config_paths = vec![ENV.to_string()];
    let observed = with_instances(
        observed_state(vec![template(&contents), env_config("B=1\n")]),
        TEMPLATE,
        &[INSTANCE],
    );

    let default_plan = plan(&desired, &observed).expect("plan");
    assert!(activation_targets(&default_plan).is_empty());
    assert_eq!(
        template_instance_dispositions(&desired, &observed, false)
            .get(TEMPLATE)
            .cloned(),
        Some(vec![instance_note(TemplateInstanceDisposition::KeepsOldDefinition)])
    );

    let restart_plan = plan_with_instance_restarts(&desired, &observed, true).expect("plan");
    assert_eq!(
        actions_of(&restart_plan),
        vec![
            (PlanActionType::WriteQuadlet, ENV.to_string()),
            (PlanActionType::RestartUnit, INSTANCE.to_string()),
        ]
    );
}

#[test]
fn config_removal_reaches_template_instances() {
    let contents = format!("[Container]\nImage=a\nEnvironmentFile=-{ENV}\n");
    let desired = desired_state(vec![template(&contents)]);
    let observed = with_instances(
        observed_state(vec![template(&contents), env_config("B=1\n")]),
        TEMPLATE,
        &[INSTANCE],
    );
    assert_eq!(
        template_instance_dispositions(&desired, &observed, true)
            .get(TEMPLATE)
            .cloned(),
        Some(vec![instance_note(TemplateInstanceDisposition::Restart)])
    );
}

#[test]
fn template_and_config_changing_together_restart_each_instance_once() {
    let old = format!("[Container]\nImage=a\nEnvironmentFile={ENV}\n");
    let new = format!("[Container]\nImage=b\nEnvironmentFile={ENV}\n");
    let mut desired = desired_state(vec![template(&new), env_config("B=2\n")]);
    desired.managed_config_paths = vec![ENV.to_string()];
    let observed = with_instances(
        observed_state(vec![template(&old), env_config("B=1\n")]),
        TEMPLATE,
        &["site-build@a.service", "site-build@b.service"],
    );
    let plan = plan_with_instance_restarts(&desired, &observed, true).expect("plan");
    assert_eq!(
        activation_targets(&plan),
        vec!["site-build@a.service", "site-build@b.service"]
    );
}

#[test]
fn volume_template_instances_get_no_instance_actions() {
    let volume = "cache@.volume";
    let desired = desired_state(vec![file_workload(volume, QuadletType::Volume, "[Volume]\nX=2\n")]);
    let observed = with_instances(
        observed_state(vec![file_workload(volume, QuadletType::Volume, "[Volume]\nX=1\n")]),
        volume,
        &["cache-volume@main.service"],
    );
    let plan = plan_with_instance_restarts(&desired, &observed, true).expect("plan");
    assert!(activation_targets(&plan).is_empty(), "{:?}", actions_of(&plan));
    let removal = plan_with_instance_restarts(&desired_state(Vec::new()), &observed, true)
        .expect("plan");
    assert!(activation_targets(&removal).is_empty(), "{:?}", actions_of(&removal));
}

#[test]
fn replanning_after_a_template_change_has_no_instance_actions() {
    let contents = "[Container]\nImage=b\n";
    let desired = desired_state(vec![template(contents)]);
    let observed = with_instances(
        observed_state(vec![template(contents)]),
        TEMPLATE,
        &[INSTANCE],
    );
    let plan = plan_with_instance_restarts(&desired, &observed, true).expect("plan");
    assert!(plan.actions.is_empty(), "{:?}", actions_of(&plan));
}

// ---- Socket start and restart sequence (quadlet-artifacts) ----

use PlanActionType::{ReloadSystemd, RestartUnit, StartUnit, StopUnit, WriteQuadlet};

fn socket(file_name: &str, contents: &str) -> Workload {
    file_workload(file_name, QuadletType::Socket, contents)
}

fn container(file_name: &str, contents: &str) -> Workload {
    file_workload(file_name, QuadletType::Container, contents)
}

fn dropin(file_name: &str, contents: &str) -> Workload {
    file_workload(file_name, QuadletType::SocketDropIn, contents)
}

fn with_unit(mut observed: ObservedState, unit: &str, state: UnitActiveState) -> ObservedState {
    observed.units.push(ObservedUnit {
        unit_name: unit.to_string(),
        active_state: state,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    });
    observed
}

fn step(action_type: PlanActionType, target: &str) -> (PlanActionType, String) {
    (action_type, target.to_string())
}

fn activations_of(plan: &core_ops::core::types::ReconciliationPlan, unit: &str) -> usize {
    plan.actions
        .iter()
        .filter(|action| {
            matches!(action.action_type, StartUnit | RestartUnit) && action.target == unit
        })
        .count()
}

const LISTEN_OLD: &str = "[Socket]\nListenStream=8080\n";
const LISTEN_NEW: &str = "[Socket]\nListenStream=127.0.0.1:8080\n";

fn traefik_socket_plan(state: UnitActiveState) -> core_ops::core::types::ReconciliationPlan {
    let desired = desired_state(vec![socket("traefik.socket", LISTEN_NEW)]);
    let observed = with_unit(
        observed_state(vec![socket("traefik.socket", LISTEN_OLD)]),
        "traefik.service",
        state,
    );
    plan(&desired, &observed).expect("plan")
}

#[test]
fn socket_change_with_active_service_stops_and_starts_it_around_the_restart() {
    assert_eq!(
        actions_of(&traefik_socket_plan(UnitActiveState::Active)),
        vec![
            step(WriteQuadlet, "traefik.socket"),
            step(ReloadSystemd, "traefik.socket"),
            step(StopUnit, "traefik.service"),
            step(RestartUnit, "traefik.socket"),
            step(StartUnit, "traefik.service"),
        ]
    );
}

#[test]
fn socket_change_with_inactive_service_restarts_only_the_socket() {
    assert_eq!(
        actions_of(&traefik_socket_plan(UnitActiveState::Inactive)),
        vec![
            step(WriteQuadlet, "traefik.socket"),
            step(ReloadSystemd, "traefik.socket"),
            step(RestartUnit, "traefik.socket"),
        ]
    );
}

#[test]
fn socket_change_with_failed_service_counts_as_not_active() {
    assert_eq!(
        actions_of(&traefik_socket_plan(UnitActiveState::Failed)),
        vec![
            step(WriteQuadlet, "traefik.socket"),
            step(ReloadSystemd, "traefik.socket"),
            step(RestartUnit, "traefik.socket"),
        ]
    );
}

#[test]
fn drop_in_service_override_names_the_bracketed_service() {
    let override_dropin = dropin("http.socket.d/20-x.conf", "[Socket]\nService=traefik.service\n");
    let desired = desired_state(vec![socket("http.socket", LISTEN_NEW), override_dropin.clone()]);
    let observed = with_unit(
        observed_state(vec![socket("http.socket", LISTEN_OLD), override_dropin]),
        "traefik.service",
        UnitActiveState::Active,
    );
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            step(WriteQuadlet, "http.socket"),
            step(ReloadSystemd, "http.socket"),
            step(StopUnit, "traefik.service"),
            step(RestartUnit, "http.socket"),
            step(StartUnit, "traefik.service"),
        ]
    );
}

#[test]
fn base_unit_and_drop_in_change_together_restart_the_socket_once() {
    let desired = desired_state(vec![
        socket("alpha.socket", LISTEN_NEW),
        dropin("alpha.socket.d/10-listen.conf", "[Socket]\nBacklog=2\n"),
    ]);
    let observed = observed_state(vec![
        socket("alpha.socket", LISTEN_OLD),
        dropin("alpha.socket.d/10-listen.conf", "[Socket]\nBacklog=1\n"),
    ]);
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(activations_of(&plan, "alpha.socket"), 1, "{:?}", actions_of(&plan));
}

#[test]
fn socket_and_drop_in_added_together_start_the_socket_once() {
    let desired = desired_state(vec![
        socket("alpha.socket", LISTEN_NEW),
        dropin("alpha.socket.d/10-listen.conf", "[Socket]\nBacklog=2\n"),
    ]);
    let plan = plan(&desired, &observed_state(Vec::new())).expect("plan");
    assert_eq!(activations_of(&plan, "alpha.socket"), 1, "{:?}", actions_of(&plan));
}

#[test]
fn socket_added_while_its_service_is_inactive_starts_only_the_socket() {
    let desired = desired_state(vec![socket("job.socket", LISTEN_NEW)]);
    let observed = with_unit(
        observed_state(Vec::new()),
        "job.service",
        UnitActiveState::Inactive,
    );
    assert_eq!(
        actions_of(&plan(&desired, &observed).expect("plan")),
        vec![
            step(WriteQuadlet, "job.socket"),
            step(ReloadSystemd, "job.socket"),
            step(StartUnit, "job.socket"),
        ]
    );
}

const APP_V1: &str = "[Container]\nImage=app:1\n";
const APP_V2: &str = "[Container]\nImage=app:2\n";

#[test]
fn socket_added_to_a_running_service_stops_and_starts_it_once() {
    let desired = desired_state(vec![
        socket("app.socket", LISTEN_NEW),
        container("app.container", APP_V1),
    ]);
    let observed = with_unit(
        observed_state(vec![container("app.container", APP_V1)]),
        "app.service",
        UnitActiveState::Active,
    );
    assert_eq!(
        actions_of(&plan(&desired, &observed).expect("plan")),
        vec![
            step(WriteQuadlet, "app.socket"),
            step(ReloadSystemd, "app.socket"),
            step(StopUnit, "app.service"),
            step(StartUnit, "app.socket"),
            step(StartUnit, "app.service"),
        ]
    );
}

#[test]
fn socket_created_alongside_its_container_starts_the_service_once_after_the_socket() {
    let desired = desired_state(vec![
        socket("app.socket", LISTEN_NEW),
        container("app.container", APP_V1),
    ]);
    assert_eq!(
        actions_of(&plan(&desired, &observed_state(Vec::new())).expect("plan")),
        vec![
            step(WriteQuadlet, "app.container"),
            step(ReloadSystemd, "app.container"),
            step(WriteQuadlet, "app.socket"),
            step(ReloadSystemd, "app.socket"),
            step(StartUnit, "app.socket"),
            step(StartUnit, "app.service"),
        ]
    );
}

#[test]
fn two_sockets_activating_one_running_service_bracket_it_once() {
    let service = "Service=traefik.service\n";
    let desired = desired_state(vec![
        socket("http.socket", &format!("{LISTEN_NEW}{service}")),
        socket("https.socket", &format!("[Socket]\nListenStream=443\n{service}")),
    ]);
    let observed = with_unit(
        observed_state(vec![
            socket("http.socket", &format!("{LISTEN_OLD}{service}")),
            socket("https.socket", &format!("[Socket]\nListenStream=8443\n{service}")),
        ]),
        "traefik.service",
        UnitActiveState::Active,
    );
    assert_eq!(
        actions_of(&plan(&desired, &observed).expect("plan")),
        vec![
            step(WriteQuadlet, "http.socket"),
            step(ReloadSystemd, "http.socket"),
            step(StopUnit, "traefik.service"),
            step(RestartUnit, "http.socket"),
            step(WriteQuadlet, "https.socket"),
            step(ReloadSystemd, "https.socket"),
            step(RestartUnit, "https.socket"),
            step(StartUnit, "traefik.service"),
        ]
    );
}

fn app_socket_and_container_change(
    socket_observed: bool,
    state: UnitActiveState,
) -> Vec<(PlanActionType, String)> {
    let desired = desired_state(vec![
        socket("app.socket", LISTEN_NEW),
        container("app.container", APP_V2),
    ]);
    let mut host = vec![container("app.container", APP_V1)];
    if socket_observed {
        host.push(socket("app.socket", LISTEN_OLD));
    }
    let observed = with_unit(observed_state(host), "app.service", state);
    actions_of(&plan(&desired, &observed).expect("plan"))
}

#[test]
fn container_and_socket_change_while_the_service_runs() {
    assert_eq!(
        app_socket_and_container_change(true, UnitActiveState::Active),
        vec![
            step(WriteQuadlet, "app.container"),
            step(ReloadSystemd, "app.container"),
            step(WriteQuadlet, "app.socket"),
            step(ReloadSystemd, "app.socket"),
            step(StopUnit, "app.service"),
            step(RestartUnit, "app.socket"),
            step(RestartUnit, "app.service"),
        ]
    );
}

#[test]
fn socket_added_while_its_changed_container_runs() {
    assert_eq!(
        app_socket_and_container_change(false, UnitActiveState::Active),
        vec![
            step(WriteQuadlet, "app.container"),
            step(ReloadSystemd, "app.container"),
            step(WriteQuadlet, "app.socket"),
            step(ReloadSystemd, "app.socket"),
            step(StopUnit, "app.service"),
            step(StartUnit, "app.socket"),
            step(RestartUnit, "app.service"),
        ]
    );
}

#[test]
fn container_and_socket_change_while_the_service_is_inactive() {
    assert_eq!(
        app_socket_and_container_change(true, UnitActiveState::Inactive),
        vec![
            step(WriteQuadlet, "app.container"),
            step(ReloadSystemd, "app.container"),
            step(WriteQuadlet, "app.socket"),
            step(ReloadSystemd, "app.socket"),
            step(RestartUnit, "app.socket"),
            step(RestartUnit, "app.service"),
        ]
    );
}

#[test]
fn socket_change_while_its_containers_service_is_inactive_starts_no_service() {
    let desired = desired_state(vec![
        socket("app.socket", LISTEN_NEW),
        container("app.container", APP_V1),
    ]);
    let observed = with_unit(
        observed_state(vec![
            socket("app.socket", LISTEN_OLD),
            container("app.container", APP_V1),
        ]),
        "app.service",
        UnitActiveState::Inactive,
    );
    assert_eq!(
        actions_of(&plan(&desired, &observed).expect("plan")),
        vec![
            step(WriteQuadlet, "app.socket"),
            step(ReloadSystemd, "app.socket"),
            step(RestartUnit, "app.socket"),
        ]
    );
}

#[test]
fn drop_in_change_while_the_service_runs_brackets_the_socket_restart() {
    let desired = desired_state(vec![
        socket("alpha.socket", LISTEN_OLD),
        dropin("alpha.socket.d/10-listen.conf", "[Socket]\nBacklog=2\n"),
    ]);
    let observed = with_unit(
        observed_state(vec![
            socket("alpha.socket", LISTEN_OLD),
            dropin("alpha.socket.d/10-listen.conf", "[Socket]\nBacklog=1\n"),
        ]),
        "alpha.service",
        UnitActiveState::Active,
    );
    assert_eq!(
        actions_of(&plan(&desired, &observed).expect("plan")),
        vec![
            step(WriteQuadlet, "alpha.socket.d/10-listen.conf"),
            step(ReloadSystemd, "alpha.socket.d/10-listen.conf"),
            step(StopUnit, "alpha.service"),
            step(RestartUnit, "alpha.socket"),
            step(StartUnit, "alpha.service"),
        ]
    );
}

#[test]
fn template_socket_change_with_active_template_service_gets_no_bracket() {
    let desired = desired_state(vec![
        socket("app@.socket", LISTEN_NEW),
        container("app@.container", APP_V2),
    ]);
    let observed = with_unit(
        observed_state(vec![
            socket("app@.socket", LISTEN_OLD),
            container("app@.container", APP_V1),
        ]),
        "app@.service",
        UnitActiveState::Active,
    );
    let plan = plan(&desired, &observed).expect("plan");
    assert!(activation_targets(&plan).is_empty(), "{:?}", actions_of(&plan));
}

fn echo_socket_plan(socket_contents: [&str; 2], dropin_contents: Option<&str>) -> Vec<(PlanActionType, String)> {
    let mut desired = vec![socket("echo.socket", socket_contents[1])];
    let mut host = vec![socket("echo.socket", socket_contents[0])];
    if let Some(contents) = dropin_contents {
        desired.push(dropin("echo.socket.d/10-accept.conf", contents));
        host.push(dropin("echo.socket.d/10-accept.conf", contents));
    }
    let observed = with_unit(observed_state(host), "echo.service", UnitActiveState::Active);
    actions_of(&plan(&desired_state(desired), &observed).expect("plan"))
}

#[test]
fn accepting_socket_change_leaves_an_unrelated_same_stem_service_alone() {
    assert_eq!(
        echo_socket_plan(
            [
                "[Socket]\nListenStream=7\nAccept=yes\n",
                "[Socket]\nListenStream=127.0.0.1:7\nAccept=yes\n",
            ],
            None,
        ),
        vec![
            step(WriteQuadlet, "echo.socket"),
            step(ReloadSystemd, "echo.socket"),
            step(RestartUnit, "echo.socket"),
        ]
    );
}

#[test]
fn accept_set_in_a_drop_in_also_skips_the_service_bracket() {
    assert_eq!(
        echo_socket_plan(
            ["[Socket]\nListenStream=7\n", "[Socket]\nListenStream=127.0.0.1:7\n"],
            Some("[Socket]\nAccept=true\n"),
        ),
        vec![
            step(WriteQuadlet, "echo.socket"),
            step(ReloadSystemd, "echo.socket"),
            step(RestartUnit, "echo.socket"),
        ]
    );
}

#[test]
fn accept_reset_in_a_drop_in_restores_the_service_bracket() {
    assert_eq!(
        echo_socket_plan(
            [
                "[Socket]\nListenStream=7\nAccept=yes\n",
                "[Socket]\nListenStream=127.0.0.1:7\nAccept=yes\n",
            ],
            Some("[Socket]\nAccept=\n"),
        ),
        vec![
            step(WriteQuadlet, "echo.socket"),
            step(ReloadSystemd, "echo.socket"),
            step(StopUnit, "echo.service"),
            step(RestartUnit, "echo.socket"),
            step(StartUnit, "echo.service"),
        ]
    );
}

#[test]
fn template_socket_drop_in_change_never_brackets_a_shared_service() {
    let shared = container("shared.container", APP_V1);
    let template = socket("app@.socket", "[Socket]\nListenStream=9\nService=shared.service\n");
    let desired = desired_state(vec![
        template.clone(),
        dropin("app@.socket.d/10.conf", "[Socket]\nBacklog=2\n"),
        shared.clone(),
    ]);
    let observed = with_unit(
        observed_state(vec![
            template,
            dropin("app@.socket.d/10.conf", "[Socket]\nBacklog=1\n"),
            shared,
        ]),
        "shared.service",
        UnitActiveState::Active,
    );
    let plan = plan(&desired, &observed).expect("plan");
    assert!(activation_targets(&plan).is_empty(), "{:?}", actions_of(&plan));
}

#[test]
fn whitespace_around_the_service_assignment_names_the_bracketed_service() {
    let desired = desired_state(vec![socket(
        "http.socket",
        "[Socket]\nListenStream=127.0.0.1:80\nService = traefik.service\n",
    )]);
    let observed = with_unit(
        with_unit(
            observed_state(vec![socket(
                "http.socket",
                "[Socket]\nListenStream=80\nService = traefik.service\n",
            )]),
            "traefik.service",
            UnitActiveState::Active,
        ),
        "http.service",
        UnitActiveState::Active,
    );
    assert_eq!(
        actions_of(&plan(&desired, &observed).expect("plan")),
        vec![
            step(WriteQuadlet, "http.socket"),
            step(ReloadSystemd, "http.socket"),
            step(StopUnit, "traefik.service"),
            step(RestartUnit, "http.socket"),
            step(StartUnit, "traefik.service"),
        ]
    );
}

#[test]
fn whitespace_around_the_accept_assignment_still_skips_the_bracket() {
    assert_eq!(
        echo_socket_plan(
            ["[Socket]\nListenStream=7\n", "[Socket]\nListenStream=127.0.0.1:7\n"],
            Some("[Socket]\nAccept = yes\n"),
        ),
        vec![
            step(WriteQuadlet, "echo.socket"),
            step(ReloadSystemd, "echo.socket"),
            step(RestartUnit, "echo.socket"),
        ]
    );
}

// ---- Socket changes restart no dependents (quadlet-artifacts) ----

use core_ops::core::evaluate::build_desired_snapshot_from_state;
use core_ops::io::observed::build_observed_snapshot;

const APP_ENV: &str = "/etc/app/env";

/// Classification and reason of `object_id` in the deterministic plan, built
/// from snapshots the way `plan` builds them.
fn deterministic_action(
    desired: &DesiredState,
    observed: &ObservedState,
    object_id: &str,
) -> (DeterministicActionClass, String) {
    let desired_snapshot = build_desired_snapshot_from_state(desired, "host:alpha");
    let actual_snapshot = build_observed_snapshot(observed, Some(desired), "host:alpha");
    let plan = plan_deterministic_reconciliation(&desired_snapshot, None, &actual_snapshot)
        .expect("deterministic plan");
    plan.actions
        .into_iter()
        .find(|action| action.object_id == object_id)
        .map(|action| (action.classification, action.reason))
        .expect("action for object")
}

#[test]
fn changed_socket_leaves_its_unchanged_consumer_no_op() {
    let app = container(
        "app.container",
        "[Container]\nImage=a\n[Unit]\nAfter=app.socket\n[Service]\nSockets=app.socket\n",
    );
    let desired = desired_state(vec![app.clone(), socket("app.socket", LISTEN_NEW)]);
    let observed = observed_state(vec![app, socket("app.socket", LISTEN_OLD)]);

    assert_eq!(
        deterministic_action(&desired, &observed, "app.socket").0,
        DeterministicActionClass::Update
    );
    assert_eq!(
        deterministic_action(&desired, &observed, "app.container").0,
        DeterministicActionClass::NoOp
    );
}

#[test]
fn added_socket_leaves_its_unchanged_consumer_no_op() {
    let app = container(
        "app.container",
        "[Container]\nImage=a\n[Unit]\nWants=app.socket\n",
    );
    let desired = desired_state(vec![app.clone(), socket("app.socket", LISTEN_NEW)]);
    let observed = observed_state(vec![app]);

    assert_eq!(
        deterministic_action(&desired, &observed, "app.socket").0,
        DeterministicActionClass::Create
    );
    assert_eq!(
        deterministic_action(&desired, &observed, "app.container").0,
        DeterministicActionClass::NoOp
    );
}

#[test]
fn changed_config_still_restarts_a_socket_consumer() {
    let app = container(
        "app.container",
        &format!(
            "[Container]\nImage=a\nEnvironmentFile={APP_ENV}\n[Unit]\nAfter=app.socket\n\
             [Service]\nSockets=app.socket\n"
        ),
    );
    let config = |contents: &str| file_workload(APP_ENV, QuadletType::ConfigFile, contents);
    let mut desired = desired_state(vec![
        app.clone(),
        socket("app.socket", LISTEN_NEW),
        config("B=2\n"),
    ]);
    desired.managed_config_paths = vec![APP_ENV.to_string()];
    let observed = observed_state(vec![app, socket("app.socket", LISTEN_OLD), config("B=1\n")]);

    assert_eq!(
        deterministic_action(&desired, &observed, "app.container"),
        (
            DeterministicActionClass::Restart,
            "restart required because /etc/app/env changed".to_string()
        )
    );
}

#[test]
fn changed_config_named_like_a_socket_still_restarts_its_consumer() {
    let path = "/etc/app/listener.socket";
    let app = container(
        "app.container",
        &format!("[Container]\nImage=a\nEnvironmentFile={path}\n"),
    );
    let config = |contents: &str| file_workload(path, QuadletType::ConfigFile, contents);
    let mut desired = desired_state(vec![app.clone(), config("B=2\n")]);
    desired.managed_config_paths = vec![path.to_string()];
    let observed = observed_state(vec![app, config("B=1\n")]);

    assert_eq!(
        deterministic_action(&desired, &observed, "app.container"),
        (
            DeterministicActionClass::Restart,
            format!("restart required because {path} changed")
        )
    );
}

// ---- On-demand units (unit-activation) ----

const FETCH: &str = "[Container]\nImage=a\n\n[Service]\nType=oneshot\n";
const FETCH_TIMER: &str = "[Timer]\nOnActiveSec=1d\nUnit=site-fetch.service\n";
const DEPLOY_V1: &str =
    "[Container]\nImage=a\nEnvironment=V=1\n\n[Service]\nType=oneshot\n\n[X-CoreOps]\nActivation=on-demand\n";
const DEPLOY_V2: &str =
    "[Container]\nImage=a\nEnvironment=V=2\n\n[Service]\nType=oneshot\n\n[X-CoreOps]\nActivation=on-demand\n";
const FETCH_ENV: &str = "/etc/site-fetch/env";

fn timer(file_name: &str, contents: &str) -> Workload {
    file_workload(file_name, QuadletType::Timer, contents)
}

/// Start and restart targets, as runtime unit names.
fn starts_of(plan: &core_ops::core::types::ReconciliationPlan) -> Vec<String> {
    plan.actions
        .iter()
        .filter(|action| matches!(action.action_type, StartUnit | RestartUnit))
        .map(|action| core_ops::core::unit::systemd_unit_for_quadlet_file(&action.target))
        .collect()
}

#[test]
fn new_timer_driven_container_is_not_started() {
    let desired = desired_state(vec![
        container("site-fetch.container", FETCH),
        timer("site-fetch.timer", FETCH_TIMER),
    ]);
    let plan = plan(&desired, &observed_state(Vec::new())).expect("plan");
    assert_eq!(starts_of(&plan), vec!["site-fetch.timer"], "{:?}", actions_of(&plan));
    assert!(actions_of(&plan).contains(&step(WriteQuadlet, "site-fetch.container")));
}

#[test]
fn changed_on_demand_container_is_rewritten_without_a_restart() {
    let desired = desired_state(vec![container("site-deploy.container", DEPLOY_V2)]);
    let observed = with_unit(
        observed_state(vec![container("site-deploy.container", DEPLOY_V1)]),
        "site-deploy.service",
        UnitActiveState::Active,
    );
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            step(WriteQuadlet, "site-deploy.container"),
            step(ReloadSystemd, "site-deploy.container"),
        ]
    );
}

#[test]
fn config_change_never_restarts_a_running_on_demand_unit() {
    let fetch = container(
        "site-fetch.container",
        &format!("{FETCH}\n[Container]\nEnvironmentFile={FETCH_ENV}\n"),
    );
    let config = |contents: &str| file_workload(FETCH_ENV, QuadletType::ConfigFile, contents);
    let mut desired = desired_state(vec![
        fetch.clone(),
        timer("site-fetch.timer", FETCH_TIMER),
        config("B=2\n"),
    ]);
    desired.managed_config_paths = vec![FETCH_ENV.to_string()];
    let observed = with_unit(
        observed_state(vec![fetch, timer("site-fetch.timer", FETCH_TIMER), config("B=1\n")]),
        "site-fetch.service",
        UnitActiveState::Active,
    );
    let plan = plan(&desired, &observed).expect("plan");
    assert!(starts_of(&plan).is_empty(), "{:?}", actions_of(&plan));
}

#[test]
fn socket_change_restarts_a_running_on_demand_service_around_the_socket() {
    let app = container(
        "app.container",
        "[Container]\nImage=a\n\n[Service]\nSockets=app.socket\n\n[X-CoreOps]\nActivation=on-demand\n",
    );
    let desired = desired_state(vec![app.clone(), socket("app.socket", LISTEN_NEW)]);
    let observed = with_unit(
        observed_state(vec![app, socket("app.socket", LISTEN_OLD)]),
        "app.service",
        UnitActiveState::Active,
    );
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            step(WriteQuadlet, "app.socket"),
            step(ReloadSystemd, "app.socket"),
            step(StopUnit, "app.service"),
            step(RestartUnit, "app.socket"),
            step(StartUnit, "app.service"),
        ]
    );
}

#[test]
fn removed_on_demand_container_is_stopped_before_removal() {
    let observed = with_unit(
        observed_state(vec![container("site-deploy.container", DEPLOY_V1)]),
        "site-deploy.service",
        UnitActiveState::Active,
    );
    let plan = plan(&desired_state(Vec::new()), &observed).expect("plan");
    let steps = actions_of(&plan);
    let stop = steps
        .iter()
        .position(|(kind, target)| {
            *kind == StopUnit
                && core_ops::core::unit::systemd_unit_for_quadlet_file(target)
                    == "site-deploy.service"
        })
        .unwrap_or_else(|| panic!("{steps:?}"));
    let remove = steps
        .iter()
        .position(|(kind, _)| *kind == PlanActionType::RemoveQuadlet)
        .unwrap_or_else(|| panic!("{steps:?}"));
    assert!(stop < remove, "{steps:?}");
}

#[test]
fn socket_created_next_to_an_inactive_on_demand_container_starts_no_service() {
    let app = container(
        "app.container",
        "[Container]\nImage=a\n\n[X-CoreOps]\nActivation=on-demand\n",
    );
    let desired = desired_state(vec![app.clone(), socket("app.socket", LISTEN_NEW)]);
    let observed = with_unit(observed_state(vec![app]), "app.service", UnitActiveState::Inactive);
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(starts_of(&plan), vec!["app.socket"], "{:?}", actions_of(&plan));
}

#[test]
fn on_demand_unit_depending_on_a_changed_config_stays_no_op() {
    let fetch = container(
        "site-fetch.container",
        &format!("{FETCH}\n[Container]\nEnvironmentFile={FETCH_ENV}\n"),
    );
    let config = |contents: &str| file_workload(FETCH_ENV, QuadletType::ConfigFile, contents);
    let mut desired = desired_state(vec![
        fetch.clone(),
        timer("site-fetch.timer", FETCH_TIMER),
        config("B=2\n"),
    ]);
    desired.managed_config_paths = vec![FETCH_ENV.to_string()];
    let observed = observed_state(vec![
        fetch,
        timer("site-fetch.timer", FETCH_TIMER),
        config("B=1\n"),
    ]);
    assert_eq!(
        deterministic_action(&desired, &observed, FETCH_ENV).0,
        DeterministicActionClass::Update
    );
    assert_eq!(
        deterministic_action(&desired, &observed, "site-fetch.container").0,
        DeterministicActionClass::NoOp
    );
}

#[test]
fn on_demand_unit_referencing_a_deleted_config_stays_no_op() {
    let fetch = container(
        "site-fetch.container",
        &format!("{FETCH}\n[Container]\nEnvironmentFile={FETCH_ENV}\n"),
    );
    let desired = desired_state(vec![fetch.clone(), timer("site-fetch.timer", FETCH_TIMER)]);
    let observed = observed_state(vec![
        fetch,
        timer("site-fetch.timer", FETCH_TIMER),
        file_workload(FETCH_ENV, QuadletType::ConfigFile, "B=1\n"),
    ]);
    assert_eq!(
        deterministic_action(&desired, &observed, "site-fetch.container").0,
        DeterministicActionClass::NoOp
    );
}

#[test]
fn failed_on_demand_unit_is_no_op_with_an_attention_only_drift_record() {
    let deploy = container("site-deploy.container", DEPLOY_V1);
    let desired = desired_state(vec![deploy.clone()]);
    let observed = observed_state(vec![deploy]);
    let desired_snapshot = build_desired_snapshot_from_state(&desired, "host:alpha");
    let actual_snapshot = build_observed_snapshot(&observed, Some(&desired), "host:alpha");
    let failure = VerificationResult {
        target: "site-deploy.container".to_string(),
        status: VerificationStatus::Failure,
        details: Some("last run failed: exit-code".to_string()),
    };
    let plan = plan_deterministic_reconciliation_with_runtime(
        &desired_snapshot,
        Some(&desired_snapshot),
        &actual_snapshot,
        &[failure],
    )
    .expect("deterministic plan");

    let action = plan
        .actions
        .iter()
        .find(|action| action.object_id == "site-deploy.container")
        .expect("action");
    assert_eq!(action.classification, DeterministicActionClass::NoOp);
    assert_eq!(action.reason, "on-demand unit's last run failed: exit-code");
    let records: Vec<_> = plan
        .drift_records
        .iter()
        .filter(|record| record.object_id == "site-deploy.container")
        .collect();
    assert_eq!(records.len(), 1, "{:?}", plan.drift_records);
    let record = records[0];
    assert_eq!(record.category, core_ops::core::types::DriftCategory::RuntimeVariance);
    assert_eq!(record.comparison_basis, "runtime_verification");
    assert!(record.attention_required);
    assert!(!record.auto_action);
}

// ── Native unit enable and disable lifecycle (unit-activation) ──

const INSTALLED_TIMER: &str =
    "[Timer]\nOnBootSec=1h\nUnit=site-fetch.service\n\n[Install]\nWantedBy=timers.target\n";
const SOCKETS_TARGET: &str = "[Socket]\nListenStream=80\n\n[Install]\nWantedBy=sockets.target\n";
const MULTI_USER_TARGET: &str =
    "[Socket]\nListenStream=80\n\n[Install]\nWantedBy=multi-user.target\n";
const NO_INSTALL: &str = "[Socket]\nListenStream=80\n";

/// Enable and disable steps of a plan.
fn enablement_of(plan: &core_ops::core::types::ReconciliationPlan) -> Vec<(PlanActionType, String)> {
    actions_of(plan)
        .into_iter()
        .filter(|(action_type, _)| {
            matches!(action_type, PlanActionType::EnableUnit | PlanActionType::DisableUnit)
        })
        .collect()
}

#[test]
fn new_installable_timer_is_enabled_after_the_reload_and_before_its_start() {
    let desired = desired_state(vec![timer("site-fetch.timer", INSTALLED_TIMER)]);
    let plan = plan(&desired, &observed_state(Vec::new())).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            step(WriteQuadlet, "site-fetch.timer"),
            step(ReloadSystemd, "site-fetch.timer"),
            step(PlanActionType::EnableUnit, "site-fetch.timer"),
            step(StartUnit, "site-fetch.timer"),
        ]
    );
}

#[test]
fn changed_install_target_reenables_the_socket() {
    let desired = desired_state(vec![socket("web.socket", MULTI_USER_TARGET)]);
    let observed = observed_state(vec![socket("web.socket", SOCKETS_TARGET)]);
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            step(WriteQuadlet, "web.socket"),
            step(ReloadSystemd, "web.socket"),
            step(PlanActionType::EnableUnit, "web.socket"),
            step(RestartUnit, "web.socket"),
        ]
    );
}

#[test]
fn removed_install_section_disables_the_socket() {
    let desired = desired_state(vec![socket("web.socket", NO_INSTALL)]);
    let observed = observed_state(vec![socket("web.socket", SOCKETS_TARGET)]);
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            step(WriteQuadlet, "web.socket"),
            step(ReloadSystemd, "web.socket"),
            step(PlanActionType::DisableUnit, "web.socket"),
            step(RestartUnit, "web.socket"),
        ]
    );
}

#[test]
fn changed_unit_without_install_before_or_after_gets_no_enablement_step() {
    let desired = desired_state(vec![socket("web.socket", "[Socket]\nListenStream=81\n")]);
    let observed = observed_state(vec![socket("web.socket", NO_INSTALL)]);
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(enablement_of(&plan), Vec::new());
}

#[test]
fn removed_timer_is_stopped_disabled_then_deleted() {
    let observed = observed_state(vec![timer("site-fetch.timer", INSTALLED_TIMER)]);
    let plan = plan(&desired_state(Vec::new()), &observed).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            step(StopUnit, "site-fetch.timer"),
            step(PlanActionType::DisableUnit, "site-fetch.timer"),
            step(PlanActionType::RemoveQuadlet, "site-fetch.timer"),
            step(ReloadSystemd, "site-fetch.timer"),
        ]
    );
}

#[test]
fn new_container_with_an_install_section_gets_no_enablement_step() {
    let contents = "[Container]\nImage=alpha\n\n[Install]\nWantedBy=default.target\n";
    let desired = desired_state(vec![container("alpha.container", contents)]);
    let added = plan(&desired, &observed_state(Vec::new())).expect("plan");
    assert_eq!(enablement_of(&added), Vec::new());
    let observed = observed_state(vec![container("alpha.container", contents)]);
    let removed = plan(&desired_state(Vec::new()), &observed).expect("plan");
    assert_eq!(enablement_of(&removed), Vec::new());
}

#[test]
fn template_timer_is_never_enabled_or_disabled() {
    let v1 = "[Timer]\nOnCalendar=daily\n\n[Install]\nWantedBy=timers.target\n";
    let v2 = "[Timer]\nOnCalendar=weekly\n\n[Install]\nWantedBy=timers.target\n";
    let added = plan(
        &desired_state(vec![timer("backup@.timer", v1)]),
        &observed_state(Vec::new()),
    )
    .expect("plan");
    let changed = plan(
        &desired_state(vec![timer("backup@.timer", v2)]),
        &observed_state(vec![timer("backup@.timer", v1)]),
    )
    .expect("plan");
    let removed = plan(
        &desired_state(Vec::new()),
        &observed_state(vec![timer("backup@.timer", v1)]),
    )
    .expect("plan");
    for plan in [added, changed, removed] {
        assert_eq!(enablement_of(&plan), Vec::new(), "{:?}", actions_of(&plan));
    }
}

// ── Native services (quadlet-artifacts, reconciliation) ──

const RELAY_V1: &str = "[Service]\nExecStart=/usr/bin/sleep infinity\n";
const RELAY_V2: &str = "[Service]\nExecStart=/usr/bin/sleep infinity\nEnvironment=V=2\n";
const CLEANUP: &str = "[Service]\nType=oneshot\nExecStart=/usr/bin/true\n";
const CLEANUP_TIMER: &str = "[Timer]\nOnBootSec=1h\nUnit=cleanup.service\n";

fn native_service(file_name: &str, contents: &str) -> Workload {
    file_workload(file_name, QuadletType::Service, contents)
}

#[test]
fn new_native_service_is_written_reloaded_and_started() {
    let desired = desired_state(vec![native_service("relay.service", RELAY_V1)]);
    assert_eq!(
        actions_of(&plan(&desired, &observed_state(Vec::new())).expect("plan")),
        vec![
            step(WriteQuadlet, "relay.service"),
            step(ReloadSystemd, "relay.service"),
            step(StartUnit, "relay.service"),
        ]
    );
}

#[test]
fn changed_native_service_is_restarted() {
    let desired = desired_state(vec![native_service("relay.service", RELAY_V2)]);
    let observed = with_unit(
        observed_state(vec![native_service("relay.service", RELAY_V1)]),
        "relay.service",
        UnitActiveState::Active,
    );
    assert_eq!(
        actions_of(&plan(&desired, &observed).expect("plan")),
        vec![
            step(WriteQuadlet, "relay.service"),
            step(ReloadSystemd, "relay.service"),
            step(RestartUnit, "relay.service"),
        ]
    );
}

#[test]
fn socket_created_alongside_its_native_service_starts_the_service_once_after_the_socket() {
    let desired = desired_state(vec![
        socket("echo.socket", LISTEN_NEW),
        native_service("echo.service", RELAY_V1),
    ]);
    let plan = plan(&desired, &observed_state(Vec::new())).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            step(WriteQuadlet, "echo.service"),
            step(ReloadSystemd, "echo.service"),
            step(WriteQuadlet, "echo.socket"),
            step(ReloadSystemd, "echo.socket"),
            step(StartUnit, "echo.socket"),
            step(StartUnit, "echo.service"),
        ]
    );
    assert_eq!(activations_of(&plan, "echo.service"), 1);
}

#[test]
fn changed_socket_activated_native_service_is_restarted_once() {
    let desired = desired_state(vec![
        socket("echo.socket", LISTEN_NEW),
        native_service("echo.service", RELAY_V2),
    ]);
    let observed = with_unit(
        observed_state(vec![
            socket("echo.socket", LISTEN_NEW),
            native_service("echo.service", RELAY_V1),
        ]),
        "echo.service",
        UnitActiveState::Active,
    );
    let plan = plan(&desired, &observed).expect("plan");
    assert_eq!(
        actions_of(&plan),
        vec![
            step(WriteQuadlet, "echo.service"),
            step(ReloadSystemd, "echo.service"),
            step(RestartUnit, "echo.service"),
        ]
    );
    assert_eq!(activations_of(&plan, "echo.service"), 1);
}

#[test]
fn native_service_sorts_before_its_timer_on_create_and_after_it_on_removal() {
    let units = vec![
        timer("cleanup.timer", CLEANUP_TIMER),
        native_service("cleanup.service", CLEANUP),
    ];
    let first_write = |actions: &[(PlanActionType, String)], kind: PlanActionType| {
        let position = |target: &str| {
            actions
                .iter()
                .position(|(action_type, t)| *action_type == kind && t == target)
                .unwrap_or_else(|| panic!("{target} in {actions:?}"))
        };
        position("cleanup.service") < position("cleanup.timer")
    };
    let created = actions_of(&plan(&desired_state(units.clone()), &observed_state(Vec::new())).expect("plan"));
    assert!(first_write(&created, WriteQuadlet), "{created:?}");
    let removed = actions_of(&plan(&desired_state(Vec::new()), &observed_state(units)).expect("plan"));
    assert!(!first_write(&removed, PlanActionType::RemoveQuadlet), "{removed:?}");
}

const ROTATE_V1: &str =
    "[Service]\nType=oneshot\nExecStart=/usr/bin/true\n\n[X-CoreOps]\nActivation=on-demand\n";
const ROTATE_V2: &str = "[Service]\nType=oneshot\nExecStart=/usr/bin/true\nEnvironment=V=2\n\n[X-CoreOps]\nActivation=on-demand\n";

#[test]
fn timer_driven_native_service_is_never_started() {
    let desired = desired_state(vec![
        native_service("cleanup.service", CLEANUP),
        timer("cleanup.timer", CLEANUP_TIMER),
    ]);
    let created = plan(&desired, &observed_state(Vec::new())).expect("plan");
    assert_eq!(starts_of(&created), vec!["cleanup.timer"], "{:?}", actions_of(&created));

    let changed_desired = desired_state(vec![
        native_service("cleanup.service", RELAY_V2),
        timer("cleanup.timer", CLEANUP_TIMER),
    ]);
    let observed = with_unit(
        observed_state(vec![
            native_service("cleanup.service", CLEANUP),
            timer("cleanup.timer", CLEANUP_TIMER),
        ]),
        "cleanup.service",
        UnitActiveState::Active,
    );
    let changed = plan(&changed_desired, &observed).expect("plan");
    assert!(starts_of(&changed).is_empty(), "{:?}", actions_of(&changed));
}

#[test]
fn marked_native_service_is_never_started_or_restarted() {
    let created = plan(
        &desired_state(vec![native_service("rotate.service", ROTATE_V1)]),
        &observed_state(Vec::new()),
    )
    .expect("plan");
    assert_eq!(
        actions_of(&created),
        vec![
            step(WriteQuadlet, "rotate.service"),
            step(ReloadSystemd, "rotate.service"),
        ]
    );
    let changed = plan(
        &desired_state(vec![native_service("rotate.service", ROTATE_V2)]),
        &with_unit(
            observed_state(vec![native_service("rotate.service", ROTATE_V1)]),
            "rotate.service",
            UnitActiveState::Active,
        ),
    )
    .expect("plan");
    assert_eq!(
        actions_of(&changed),
        vec![
            step(WriteQuadlet, "rotate.service"),
            step(ReloadSystemd, "rotate.service"),
        ]
    );
}

#[test]
fn marked_native_template_service_stays_a_template() {
    let template = native_service("backup@.service", ROTATE_V1);
    let created = plan(&desired_state(vec![template]), &observed_state(Vec::new())).expect("plan");
    assert_eq!(
        actions_of(&created),
        vec![
            step(WriteQuadlet, "backup@.service"),
            step(ReloadSystemd, "backup@.service"),
        ]
    );
}

#[test]
fn failed_on_demand_native_service_is_no_op() {
    let rotate = native_service("rotate.service", ROTATE_V1);
    let desired = desired_state(vec![rotate.clone()]);
    let observed = observed_state(vec![rotate]);
    let desired_snapshot = build_desired_snapshot_from_state(&desired, "host:alpha");
    let actual_snapshot = build_observed_snapshot(&observed, Some(&desired), "host:alpha");
    let failure = VerificationResult {
        target: "rotate.service".to_string(),
        status: VerificationStatus::Failure,
        details: Some("last run failed: exit-code".to_string()),
    };
    let plan = plan_deterministic_reconciliation_with_runtime(
        &desired_snapshot,
        Some(&desired_snapshot),
        &actual_snapshot,
        &[failure],
    )
    .expect("deterministic plan");

    let action = plan
        .actions
        .iter()
        .find(|action| action.object_id == "rotate.service")
        .expect("action");
    assert_eq!(action.classification, DeterministicActionClass::NoOp);
    assert_eq!(action.reason, "on-demand unit's last run failed: exit-code");
}

// ── Mount dependencies move from [Service] to [Unit] (mount-management) ──

const IMMICH_BASE: &str = "[Container]\nImage=immich\n";
const LEGACY_MOUNT_BLOCK: &str = "\n# mount-dependencies: core-ops\n[Service]\n\
     RequiresMountsFor=/var/lib/immich/media\n[Unit]\n\
     After=var-lib-immich-media.mount\nRequires=var-lib-immich-media.mount\n";

fn immich_mount_edit() -> core_ops::core::types::ServiceDependencyEdit {
    core_ops::core::types::ServiceDependencyEdit {
        service_name: "immich".to_string(),
        requires_mounts_for: vec!["/var/lib/immich/media".to_string()],
        after_units: vec!["var-lib-immich-media.mount".to_string()],
        requires_units: vec!["var-lib-immich-media.mount".to_string()],
    }
}

#[test]
fn consumer_deployed_with_the_legacy_service_block_updates_once() {
    let rendered = apply_service_mount_dependencies(IMMICH_BASE, &immich_mount_edit());
    let legacy = format!("{IMMICH_BASE}{LEGACY_MOUNT_BLOCK}");
    let desired = desired_state(vec![container("immich.container", &rendered)]);
    let deployed = desired_state(vec![container("immich.container", &legacy)]);
    let observed = observed_state(vec![container("immich.container", &legacy)]);

    let desired_snapshot = build_desired_snapshot_from_state(&desired, "host:alpha");
    let applied_snapshot = build_desired_snapshot_from_state(&deployed, "host:alpha");
    let actual_snapshot = build_observed_snapshot(&observed, Some(&desired), "host:alpha");
    let upgrade = plan_deterministic_reconciliation(
        &desired_snapshot,
        Some(&applied_snapshot),
        &actual_snapshot,
    )
    .expect("deterministic plan");
    let action = upgrade
        .actions
        .iter()
        .find(|action| action.object_id == "immich.container")
        .expect("action");
    assert_eq!(action.classification, DeterministicActionClass::Update);
    assert_eq!(
        action.semantic_diff.keys().collect::<Vec<_>>(),
        vec!["contents"]
    );
    // Only the generated block differs: both renderings share the authored
    // part up to the marker.
    let marker = "\n# mount-dependencies: core-ops\n";
    assert_eq!(rendered.split_once(marker).unwrap().0, IMMICH_BASE);
    assert_eq!(legacy.split_once(marker).unwrap().0, IMMICH_BASE);

    let converged = observed_state(vec![container("immich.container", &rendered)]);
    let converged_snapshot = build_observed_snapshot(&converged, Some(&desired), "host:alpha");
    let replan = plan_deterministic_reconciliation(
        &desired_snapshot,
        Some(&desired_snapshot),
        &converged_snapshot,
    )
    .expect("deterministic replan");
    assert!(replan
        .actions
        .iter()
        .all(|action| action.classification == DeterministicActionClass::NoOp));
    assert!(plan(&desired, &converged).expect("plan").actions.is_empty());
}
