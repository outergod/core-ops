use core_ops::cli::report::build_apply_output;
use core_ops::core::reconcile::normalize_verification_results_for_desired;
use core_ops::core::retry::build_retry_observation;
use core_ops::core::types::{
    Boundaries, BoundaryScope, ConvergenceStatus, DependencyEdgeKind, DesiredState,
    DeterministicActionClass, DeterministicConvergenceRecord, DeterministicPlannedAction,
    DeterministicReconciliationPlan, EnabledState, HostInfo, Invariant, ManagedObjectKind,
    MountDeclaration, MountVerificationMode, ObservedState, ObservedUnit, PathDependencyMode,
    QuadletType, RestartPolicy, SemanticDependencyEdge, SemanticDependencyGraph,
    SemanticDependencyNode, ServiceDependencyEdit, UnitActiveState, UnitDependencyMode,
    VerificationResult, VerificationStatus, Workload,
};
use core_ops::core::unit::{
    apply_service_mount_dependencies, render_automount_unit, render_mount_unit,
};
use core_ops::core::verify::{evaluate_convergence, verify_state};

fn workload(name: &str, quadlet_type: QuadletType, unit: &str) -> Workload {
    Workload {
        name: name.to_string(),
        quadlet_type,
        quadlet_contents: "[Unit]".to_string(),
        systemd_unit_name: unit.to_string(),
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

fn observed_state(units: Vec<ObservedUnit>) -> ObservedState {
    ObservedState {
        observed_revision_id: None,
        units,
        workloads: Vec::new(),
        template_instances: Default::default(),
        last_reconcile_id: None,
        host_info: Some(HostInfo {
            hostname: "alpha".to_string(),
            os_id: "fedora".to_string(),
        }),
        foreign: Default::default(),
    }
}

#[test]
fn verify_container_requires_active_unit() {
    let desired = desired_state(vec![workload(
        "alpha",
        QuadletType::Container,
        "alpha.container",
    )]);
    let observed = observed_state(vec![ObservedUnit {
        unit_name: "alpha.service".to_string(),
        active_state: UnitActiveState::Inactive,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }]);

    let results = verify_state(&desired, &observed);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].status, VerificationStatus::Failure);
}

#[test]
fn verify_volume_accepts_loaded_unit() {
    let desired = desired_state(vec![workload("gamma", QuadletType::Volume, "gamma.volume")]);
    let observed = observed_state(vec![ObservedUnit {
        unit_name: "gamma-volume.service".to_string(),
        active_state: UnitActiveState::Inactive,
        enabled_state: EnabledState::Disabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }]);

    let results = verify_state(&desired, &observed);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].status, VerificationStatus::Success);
}

#[test]
fn verification_results_normalize_runtime_units_to_managed_object_ids() {
    let desired = desired_state(vec![workload(
        "frontend",
        QuadletType::Container,
        "frontend.container",
    )]);
    let normalized = normalize_verification_results_for_desired(
        &desired,
        vec![VerificationResult {
            target: "frontend.service".to_string(),
            status: VerificationStatus::Failure,
            details: Some("unit not active: failed".to_string()),
        }],
    );

    assert_eq!(normalized.len(), 1);
    assert_eq!(normalized[0].target, "frontend.container");
}

#[test]
fn render_mount_dependencies_into_service_unit() {
    let edit = ServiceDependencyEdit {
        service_name: "immich".to_string(),
        requires_mounts_for: vec!["/var/lib/immich/media".to_string()],
        after_units: vec!["var-lib-immich-media.mount".to_string()],
        requires_units: vec!["var-lib-immich-media.mount".to_string()],
    };

    let rendered = apply_service_mount_dependencies("[Container]\nImage=immich\n", &edit);

    assert!(rendered.contains("RequiresMountsFor=/var/lib/immich/media"));
    assert!(rendered.contains("After=var-lib-immich-media.mount"));
    assert!(rendered.contains("Requires=var-lib-immich-media.mount"));
}

#[test]
fn verify_mount_requires_active_unit_and_mounted_target() {
    let mount = MountDeclaration {
        id: "immich-media".to_string(),
        target_path: "/var/lib/immich/media".to_string(),
        source: "nas:/media".to_string(),
        fstype: "nfs".to_string(),
        mount_options: vec!["rw".to_string()],
        network_backed: true,
        automount: false,
        verification_mode: MountVerificationMode::UnitAndPath,
        prepared_path: None,
    };
    let mount_workload = workload(
        "var-lib-immich-media",
        QuadletType::Mount,
        "var-lib-immich-media.mount",
    );
    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![mount_workload],
        mount_declarations: vec![mount.clone()],
        mount_dependencies: vec![core_ops::core::types::MountDependency {
            service_name: "immich".to_string(),
            mount_ids: vec!["immich-media".to_string()],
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
    let observed = observed_state(vec![ObservedUnit {
        unit_name: "var-lib-immich-media.mount".to_string(),
        active_state: UnitActiveState::Active,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }]);

    let temp = std::env::temp_dir().join(format!(
        "core_ops_mountinfo_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    std::fs::write(
        &temp,
        "36 25 0:32 / /var/lib/immich/media rw,relatime - nfs nas:/media rw\n",
    )
    .expect("write mountinfo");
    std::env::set_var("CORE_OPS_MOUNTINFO_PATH", &temp);
    let _guard = MountInfoGuard;

    let rendered_mount = render_mount_unit(&mount);
    assert_eq!(rendered_mount.0, "var-lib-immich-media.mount");

    let results = verify_state(&desired, &observed);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].status, VerificationStatus::Success);
}

#[test]
fn render_automount_unit_and_verify_active_automount() {
    let mount = MountDeclaration {
        id: "immich-media".to_string(),
        target_path: "/srv/immich/media".to_string(),
        source: "nas:/media".to_string(),
        fstype: "nfs".to_string(),
        mount_options: vec!["rw".to_string()],
        network_backed: true,
        automount: true,
        verification_mode: MountVerificationMode::UnitAndPath,
        prepared_path: None,
    };
    let automount_workload = workload(
        "srv-immich-media",
        QuadletType::Automount,
        "srv-immich-media.automount",
    );
    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![automount_workload],
        mount_declarations: vec![mount.clone()],
        mount_dependencies: vec![core_ops::core::types::MountDependency {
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
    let observed = observed_state(vec![ObservedUnit {
        unit_name: "srv-immich-media.automount".to_string(),
        active_state: UnitActiveState::Active,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }]);

    let rendered_automount = render_automount_unit(&mount).expect("automount unit");
    assert_eq!(rendered_automount.0, "srv-immich-media.automount");

    let edit = ServiceDependencyEdit {
        service_name: "immich".to_string(),
        requires_mounts_for: vec!["/srv/immich/media".to_string()],
        after_units: vec![
            "srv-immich-media.automount".to_string(),
            "srv-immich-media.mount".to_string(),
        ],
        requires_units: vec![
            "srv-immich-media.automount".to_string(),
            "srv-immich-media.mount".to_string(),
        ],
    };
    let rendered_service = apply_service_mount_dependencies("[Container]\nImage=immich\n", &edit);
    assert!(rendered_service.contains("Requires=srv-immich-media.automount srv-immich-media.mount"));

    let results = verify_state(&desired, &observed);
    assert_eq!(results[0].status, VerificationStatus::Success);
}

#[test]
fn verify_automount_backed_mount_accepts_inactive_mount_when_automount_is_active() {
    let mount = MountDeclaration {
        id: "immich-media".to_string(),
        target_path: "/srv/immich/media".to_string(),
        source: "nas:/media".to_string(),
        fstype: "nfs".to_string(),
        mount_options: vec!["rw".to_string()],
        network_backed: true,
        automount: true,
        verification_mode: MountVerificationMode::UnitAndPath,
        prepared_path: None,
    };
    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![
            workload(
                "srv-immich-media",
                QuadletType::Mount,
                "srv-immich-media.mount",
            ),
            workload(
                "srv-immich-media",
                QuadletType::Automount,
                "srv-immich-media.automount",
            ),
        ],
        mount_declarations: vec![mount],
        mount_dependencies: Vec::new(),
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };
    let observed = observed_state(vec![
        ObservedUnit {
            unit_name: "srv-immich-media.mount".to_string(),
            active_state: UnitActiveState::Inactive,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
        ObservedUnit {
            unit_name: "srv-immich-media.automount".to_string(),
            active_state: UnitActiveState::Active,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
    ]);

    let results = verify_state(&desired, &observed);
    assert_eq!(results.len(), 2);
    assert!(results
        .iter()
        .all(|result| result.status == VerificationStatus::Success));
}

#[test]
fn verify_automount_backed_mount_accepts_missing_mount_unit_when_automount_is_active() {
    let mount = MountDeclaration {
        id: "immich-media".to_string(),
        target_path: "/srv/immich/media".to_string(),
        source: "nas:/media".to_string(),
        fstype: "nfs".to_string(),
        mount_options: vec!["rw".to_string()],
        network_backed: true,
        automount: true,
        verification_mode: MountVerificationMode::UnitAndPath,
        prepared_path: None,
    };
    let desired = DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads: vec![
            workload(
                "srv-immich-media",
                QuadletType::Mount,
                "srv-immich-media.mount",
            ),
            workload(
                "srv-immich-media",
                QuadletType::Automount,
                "srv-immich-media.automount",
            ),
        ],
        mount_declarations: vec![mount],
        mount_dependencies: Vec::new(),
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    };
    let observed = observed_state(vec![ObservedUnit {
        unit_name: "srv-immich-media.automount".to_string(),
        active_state: UnitActiveState::Active,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }]);

    let results = verify_state(&desired, &observed);
    assert_eq!(results.len(), 2);
    assert!(results
        .iter()
        .all(|result| result.status == VerificationStatus::Success));
}

#[test]
fn apply_output_events_follow_phase_and_plan_order() {
    let plan = DeterministicReconciliationPlan {
        desired_revision_id: Some("rev-2".to_string()),
        baseline_revision_id: Some("rev-1".to_string()),
        requested_repository: None,
        requested_ref: None,
        last_applied_requested_repository: None,
        last_applied_requested_ref: None,
        scope_id: "host:alpha".to_string(),
        actions: vec![
            DeterministicPlannedAction {
                template_instances: Vec::new(),
                activated_service: None,
                object_id: "alpha.service".to_string(),
                classification: DeterministicActionClass::Update,
                reason: "drift".to_string(),
                dependency_context: Vec::new(),
                semantic_diff: [(
                    "contents".to_string(),
                    "desired=a actual=b applied=a".to_string(),
                )]
                .into_iter()
                .collect(),
                notes: Vec::new(),
            },
            DeterministicPlannedAction {
                template_instances: Vec::new(),
                activated_service: None,
                object_id: "beta.service".to_string(),
                classification: DeterministicActionClass::Restart,
                reason: "dependency changed".to_string(),
                dependency_context: vec!["alpha.service".to_string()],
                semantic_diff: Default::default(),
                notes: Vec::new(),
            },
            DeterministicPlannedAction {
                template_instances: Vec::new(),
                activated_service: None,
                object_id: "gamma.service".to_string(),
                classification: DeterministicActionClass::NoOp,
                reason: "no change".to_string(),
                dependency_context: Vec::new(),
                semantic_diff: Default::default(),
                notes: Vec::new(),
            },
        ],
        drift_records: Vec::new(),
        graph: SemanticDependencyGraph {
            nodes: vec![
                SemanticDependencyNode {
                    object_id: "alpha.service".to_string(),
                    object_kind: ManagedObjectKind::GeneratedUnit,
                    ordering_key: "alpha.service".to_string(),
                },
                SemanticDependencyNode {
                    object_id: "beta.service".to_string(),
                    object_kind: ManagedObjectKind::GeneratedUnit,
                    ordering_key: "beta.service".to_string(),
                },
                SemanticDependencyNode {
                    object_id: "gamma.service".to_string(),
                    object_kind: ManagedObjectKind::GeneratedUnit,
                    ordering_key: "gamma.service".to_string(),
                },
            ],
            edges: vec![SemanticDependencyEdge {
                from_object_id: "alpha.service".to_string(),
                to_object_id: "beta.service".to_string(),
                edge_kind: DependencyEdgeKind::Explicit,
                reason: "prerequisite".to_string(),
            }],
        },
    };
    let convergence = DeterministicConvergenceRecord {
        desired_revision_id: "rev-2".to_string(),
        scope_id: "host:alpha".to_string(),
        status: ConvergenceStatus::Success,
        attempt_count: 1,
        affected_objects: vec![
            "alpha.service".to_string(),
            "beta.service".to_string(),
            "gamma.service".to_string(),
        ],
        completed_actions: vec!["alpha.service".to_string(), "beta.service".to_string()],
        failed_actions: Vec::new(),
        can_continue: false,
    };
    let output = build_apply_output(&plan, &[], Some(&convergence));

    for (index, phase) in output.phases.iter().enumerate() {
        assert_eq!(phase.sequence, index);
    }
    for (index, event) in output.events.iter().enumerate() {
        assert_eq!(event.sequence, output.phases.len() + index);
    }

    let object_order = output
        .events
        .iter()
        .filter(|event| {
            matches!(
                event.state,
                core_ops::core::types::ExecutionState::Pending
                    | core_ops::core::types::ExecutionState::Unchanged
            )
        })
        .map(|event| event.object.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        object_order,
        vec!["alpha.service", "beta.service", "gamma.service"]
    );
}

#[test]
fn apply_output_uses_recovered_terminal_vocabulary_for_recovery_actions() {
    let plan = DeterministicReconciliationPlan {
        desired_revision_id: Some("rev-2".to_string()),
        baseline_revision_id: Some("rev-1".to_string()),
        requested_repository: None,
        requested_ref: None,
        last_applied_requested_repository: None,
        last_applied_requested_ref: None,
        scope_id: "host:alpha".to_string(),
        actions: vec![DeterministicPlannedAction {
            template_instances: Vec::new(),
            activated_service: None,
            object_id: "alpha.service".to_string(),
            classification: DeterministicActionClass::Recover,
            reason: "runtime reconciliation required: unit not active: failed".to_string(),
            dependency_context: Vec::new(),
            semantic_diff: Default::default(),
            notes: Vec::new(),
        }],
        drift_records: Vec::new(),
        graph: SemanticDependencyGraph {
            nodes: vec![SemanticDependencyNode {
                object_id: "alpha.service".to_string(),
                object_kind: ManagedObjectKind::GeneratedUnit,
                ordering_key: "alpha.service".to_string(),
            }],
            edges: Vec::new(),
        },
    };
    let convergence = DeterministicConvergenceRecord {
        desired_revision_id: "rev-2".to_string(),
        scope_id: "host:alpha".to_string(),
        status: ConvergenceStatus::Success,
        attempt_count: 1,
        affected_objects: vec!["alpha.service".to_string()],
        completed_actions: vec!["alpha.service".to_string()],
        failed_actions: Vec::new(),
        can_continue: true,
    };

    let output = build_apply_output(&plan, &[], Some(&convergence));
    let terminal = output
        .events
        .iter()
        .find(|event| {
            matches!(
                event.event_kind,
                core_ops::core::types::ExecutionEventKind::ObjectTerminal
            )
        })
        .expect("terminal event");

    assert_eq!(terminal.object.name, "alpha.service");
    assert_eq!(
        terminal.state,
        core_ops::core::types::ExecutionState::Recovered
    );
    assert_eq!(
        terminal.action,
        Some(core_ops::core::types::PlanEntryAction::Recover)
    );
}

struct MountInfoGuard;

impl Drop for MountInfoGuard {
    fn drop(&mut self) {
        std::env::remove_var("CORE_OPS_MOUNTINFO_PATH");
    }
}

#[test]
fn convergence_status_classifies_repeated_failure_and_honors_retry_budget() {
    let desired = desired_state(vec![workload(
        "alpha",
        QuadletType::Container,
        "alpha.container",
    )]);
    let observed = observed_state(vec![ObservedUnit {
        unit_name: "alpha.service".to_string(),
        active_state: UnitActiveState::Inactive,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }]);
    let verification_results = verify_state(&desired, &observed);
    let history = vec![
        build_retry_observation(1, &verification_results),
        build_retry_observation(2, &verification_results),
        build_retry_observation(3, &verification_results),
    ];

    let convergence = evaluate_convergence(&desired, &observed, &history, 3);

    assert_eq!(convergence.status, ConvergenceStatus::RepeatedFailure);
    assert_eq!(convergence.attempt_count, 3);
    assert!(!convergence.can_continue);
}

#[test]
fn convergence_status_classifies_blocked_and_success_cases() {
    let desired = desired_state(vec![workload(
        "alpha",
        QuadletType::Container,
        "alpha.container",
    )]);
    let blocked_observed = observed_state(vec![ObservedUnit {
        unit_name: "alpha.service".to_string(),
        active_state: UnitActiveState::Inactive,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }]);
    let blocked_history = vec![build_retry_observation(
        1,
        &[VerificationResult {
            target: "alpha.service".to_string(),
            status: VerificationStatus::Failure,
            details: Some("blocked: unit not active".to_string()),
        }],
    )];
    let blocked = evaluate_convergence(&desired, &blocked_observed, &blocked_history, 3);
    assert_eq!(blocked.status, ConvergenceStatus::Blocked);

    let success_observed = observed_state(vec![ObservedUnit {
        unit_name: "alpha.service".to_string(),
        active_state: UnitActiveState::Active,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }]);
    let success_history = vec![build_retry_observation(
        1,
        &verify_state(&desired, &success_observed),
    )];
    let success = evaluate_convergence(&desired, &success_observed, &success_history, 3);
    assert_eq!(success.status, ConvergenceStatus::Success);
}

fn socket_workload(unit_name: &str, target_service: &str) -> Workload {
    let contents = format!(
        "[Socket]\nListenStream=80\nFileDescriptorName=web\nService={target_service}\n\n[Install]\nWantedBy=sockets.target\n"
    );
    Workload {
        name: unit_name.trim_end_matches(".socket").to_string(),
        quadlet_type: QuadletType::Socket,
        quadlet_contents: contents,
        systemd_unit_name: unit_name.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

fn config_workload(target_path: &str) -> Workload {
    Workload {
        name: target_path.to_string(),
        quadlet_type: QuadletType::ConfigFile,
        quadlet_contents: "# config".to_string(),
        systemd_unit_name: target_path.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

#[test]
fn verify_socket_activated_service_inactive_passes_when_socket_is_active() {
    // Regression for fix-socket-activated-verification: a socket-activated
    // service is correctly Inactive until first connection. Verification must
    // accept that state when at least one of its triggering sockets is Active,
    // because systemd will start the service on demand.
    let desired = desired_state(vec![
        workload("traefik", QuadletType::Container, "traefik.container"),
        socket_workload("http.socket", "traefik.service"),
        socket_workload("https.socket", "traefik.service"),
    ]);
    let observed = observed_state(vec![
        ObservedUnit {
            unit_name: "traefik.service".to_string(),
            active_state: UnitActiveState::Inactive,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
        ObservedUnit {
            unit_name: "http.socket".to_string(),
            active_state: UnitActiveState::Active,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: Some("enabled".to_string()),
            result: None,
        },
        ObservedUnit {
            unit_name: "https.socket".to_string(),
            active_state: UnitActiveState::Active,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: Some("enabled".to_string()),
            result: None,
        },
    ]);

    let results = verify_state(&desired, &observed);
    assert_eq!(results.len(), 3, "results: {:?}", results);
    assert!(
        results
            .iter()
            .all(|r| r.status == VerificationStatus::Success),
        "every workload should verify; got {:?}",
        results
    );
}

#[test]
fn verify_socket_activated_service_failed_state_still_fails() {
    // The Failed state means the service started and crashed. Active sockets
    // do not absolve a Failed service, only an Inactive one.
    let desired = desired_state(vec![
        workload("traefik", QuadletType::Container, "traefik.container"),
        socket_workload("http.socket", "traefik.service"),
    ]);
    let observed = observed_state(vec![
        ObservedUnit {
            unit_name: "traefik.service".to_string(),
            active_state: UnitActiveState::Failed,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
        ObservedUnit {
            unit_name: "http.socket".to_string(),
            active_state: UnitActiveState::Active,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: Some("enabled".to_string()),
            result: None,
        },
    ]);

    let results = verify_state(&desired, &observed);
    let service_result = results
        .iter()
        .find(|r| r.target == "traefik.service")
        .expect("traefik.service result");
    assert_eq!(service_result.status, VerificationStatus::Failure);
}

#[test]
fn verify_socket_activated_service_inactive_socket_inactive_fails() {
    // No Active socket -> nothing will trigger the service -> genuine failure.
    let desired = desired_state(vec![
        workload("traefik", QuadletType::Container, "traefik.container"),
        socket_workload("http.socket", "traefik.service"),
    ]);
    let observed = observed_state(vec![
        ObservedUnit {
            unit_name: "traefik.service".to_string(),
            active_state: UnitActiveState::Inactive,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
        ObservedUnit {
            unit_name: "http.socket".to_string(),
            active_state: UnitActiveState::Inactive,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
    ]);

    let results = verify_state(&desired, &observed);
    let service_result = results
        .iter()
        .find(|r| r.target == "traefik.service")
        .expect("traefik.service result");
    assert_eq!(service_result.status, VerificationStatus::Failure);
}

#[test]
fn alias_normalisation_does_not_misroute_failures_to_config_files() {
    // Regression for fix-socket-activated-verification, alias half: a config
    // file's target_path passed through systemd_unit_for_quadlet_file's
    // catch-all yields `<stem>.service`, which used to collide with the real
    // service's runtime unit name and steal failure attribution. The fix is
    // to skip ConfigFile workloads when populating desired_target_aliases.
    let desired = desired_state(vec![
        workload("traefik", QuadletType::Container, "traefik.container"),
        config_workload("/etc/traefik/traefik.toml"),
    ]);

    let normalized = normalize_verification_results_for_desired(
        &desired,
        vec![VerificationResult {
            target: "traefik.service".to_string(),
            status: VerificationStatus::Failure,
            details: Some("unit not active: Inactive".to_string()),
        }],
    );

    assert_eq!(normalized.len(), 1);
    assert_eq!(
        normalized[0].target, "traefik.container",
        "traefik.service failure must route to traefik.container, not the config file"
    );
}

#[test]
fn socket_target_resolution_honours_drop_in_overrides_with_last_assignment_winning() {
    // Codex P2: `Service=` is single-valued; systemd applies last-write-wins
    // when a socket has drop-ins on disk at /etc/systemd/system/<sock>.d/.
    // A drop-in retargeting the socket from `frontend.service` to
    // `frontend-api.service` must shift socket-activation acceptance to the
    // new target — otherwise the verifier blesses the wrong Inactive service
    // and fails the actual one.
    let mut base_socket = Workload {
        name: "frontend".to_string(),
        quadlet_type: QuadletType::Socket,
        quadlet_contents: "[Socket]\nListenStream=80\nService=frontend.service\n".to_string(),
        systemd_unit_name: "frontend.socket".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    // Make the .conf file lex-later so we know it overrides.
    let dropin = Workload {
        name: "frontend.socket.d/20-retarget.conf".to_string(),
        quadlet_type: QuadletType::SocketDropIn,
        quadlet_contents: "[Socket]\nService=frontend-api.service\n".to_string(),
        systemd_unit_name: "frontend.socket.d/20-retarget.conf".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    // sanity: no aliasing weirdness if the base ordering is what's at play
    let _ = &mut base_socket;

    let desired = desired_state(vec![
        workload("frontend", QuadletType::Container, "frontend.container"),
        workload(
            "frontend-api",
            QuadletType::Container,
            "frontend-api.container",
        ),
        base_socket,
        dropin,
    ]);
    let observed = observed_state(vec![
        ObservedUnit {
            unit_name: "frontend.service".to_string(),
            active_state: UnitActiveState::Inactive,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
        ObservedUnit {
            unit_name: "frontend-api.service".to_string(),
            active_state: UnitActiveState::Inactive,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
        ObservedUnit {
            unit_name: "frontend.socket".to_string(),
            active_state: UnitActiveState::Active,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
    ]);

    let results = verify_state(&desired, &observed);
    let frontend = results
        .iter()
        .find(|r| r.target == "frontend.service")
        .expect("frontend.service result");
    let frontend_api = results
        .iter()
        .find(|r| r.target == "frontend-api.service")
        .expect("frontend-api.service result");

    assert_eq!(
        frontend.status,
        VerificationStatus::Failure,
        "frontend.service is no longer the socket target after the drop-in override; \
         Inactive without an Active trigger must fail"
    );
    assert_eq!(
        frontend_api.status,
        VerificationStatus::Success,
        "frontend-api.service is the effective post-override target; \
         Inactive paired with Active frontend.socket must verify"
    );
}

#[test]
fn socket_target_resolution_empty_assignment_resets_to_default_stem_service() {
    // systemd: `Service=` (empty) resets to default. Default for `frontend.socket`
    // is `frontend.service`. A drop-in containing only an empty assignment must
    // forget any prior non-empty assignment and revert to the stem default.
    let base_socket = Workload {
        name: "frontend".to_string(),
        quadlet_type: QuadletType::Socket,
        quadlet_contents: "[Socket]\nService=other.service\n".to_string(),
        systemd_unit_name: "frontend.socket".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    let reset_dropin = Workload {
        name: "frontend.socket.d/30-reset.conf".to_string(),
        quadlet_type: QuadletType::SocketDropIn,
        quadlet_contents: "[Socket]\nService=\n".to_string(),
        systemd_unit_name: "frontend.socket.d/30-reset.conf".to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    };
    let desired = desired_state(vec![
        workload("frontend", QuadletType::Container, "frontend.container"),
        base_socket,
        reset_dropin,
    ]);
    let observed = observed_state(vec![
        ObservedUnit {
            unit_name: "frontend.service".to_string(),
            active_state: UnitActiveState::Inactive,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
        ObservedUnit {
            unit_name: "frontend.socket".to_string(),
            active_state: UnitActiveState::Active,
            enabled_state: EnabledState::Enabled,
            load_state: None,
            unit_file_state: None,
            result: None,
        },
    ]);

    let results = verify_state(&desired, &observed);
    let frontend = results
        .iter()
        .find(|r| r.target == "frontend.service")
        .expect("frontend.service result");
    assert_eq!(
        frontend.status,
        VerificationStatus::Success,
        "empty `Service=` resets to default stem `<frontend>.service`; the now-default-target \
         service paired with an Active socket should verify as converged"
    );
}

#[test]
fn alias_normalisation_does_not_misroute_failures_to_socket_dropins() {
    // Same shape as the ConfigFile case but for SocketDropIn. A drop-in's
    // systemd_unit_name is `<unit>.socket.d/<file>.conf`; passing that through
    // systemd_unit_for_quadlet_file yields a synthesised `.service` that can
    // collide with a real runtime unit. SocketDropIn workloads must not
    // contribute aliases.
    let mut dropin = workload(
        "traefik.socket.d/10-extra.conf",
        QuadletType::SocketDropIn,
        "traefik.socket.d/10-extra.conf",
    );
    dropin.quadlet_contents = "[Socket]\nFileDescriptorName=extra\n".to_string();

    let desired = desired_state(vec![
        workload("traefik", QuadletType::Container, "traefik.container"),
        dropin,
    ]);

    let normalized = normalize_verification_results_for_desired(
        &desired,
        vec![VerificationResult {
            target: "traefik.service".to_string(),
            status: VerificationStatus::Failure,
            details: Some("unit not active: Inactive".to_string()),
        }],
    );

    assert_eq!(normalized.len(), 1);
    assert_eq!(normalized[0].target, "traefik.container");
}

#[test]
fn desired_template_without_instances_is_not_verified_and_converges() {
    let desired = desired_state(vec![
        workload("site-build@", QuadletType::Container, "site-build@.container"),
        workload("backup@", QuadletType::Timer, "backup@.timer"),
        workload("alpha", QuadletType::Container, "alpha.container"),
    ]);
    let observed = observed_state(vec![ObservedUnit {
        unit_name: "alpha.service".to_string(),
        active_state: UnitActiveState::Active,
        enabled_state: EnabledState::Enabled,
        load_state: None,
        unit_file_state: None,
        result: None,
    }]);

    let results = verify_state(&desired, &observed);
    let targets: Vec<&str> = results.iter().map(|r| r.target.as_str()).collect();
    assert_eq!(targets, vec!["alpha.service"]);

    let history = vec![build_retry_observation(1, &results)];
    let convergence = evaluate_convergence(&desired, &observed, &history, 3);
    assert_eq!(convergence.status, ConvergenceStatus::Success);
}

#[test]
fn blocked_template_fails_verification() {
    let desired = desired_state(vec![workload(
        "site-build@",
        QuadletType::Container,
        "site-build@.container",
    )]);
    let mut observed = observed_state(Vec::new());
    observed.foreign.blocked.insert(
        "site-build@.container".to_string(),
        "shadowed by /etc/containers/systemd/site-build@.container; rerun with --adopt"
            .to_string(),
    );

    let results = verify_state(&desired, &observed);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].status, VerificationStatus::Failure);

    let history = vec![build_retry_observation(1, &results)];
    let convergence = evaluate_convergence(&desired, &observed, &history, 3);
    assert_ne!(convergence.status, ConvergenceStatus::Success);
}

// ── On-demand units (unit-activation) ──

fn unit_source(name: &str, quadlet_type: QuadletType, contents: &str) -> Workload {
    Workload {
        name: name.split('.').next().unwrap_or(name).to_string(),
        quadlet_type,
        quadlet_contents: contents.to_string(),
        systemd_unit_name: name.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

fn on_demand(units: &[Workload]) -> Vec<String> {
    core_ops::core::verify::on_demand_workload_units(units)
        .into_iter()
        .collect()
}

const ONESHOT: &str = "[Container]\nImage=alpine\n\n[Service]\nType=oneshot\n";
const MARKED: &str =
    "[Container]\nImage=alpine\n\n[Service]\nType=oneshot\n\n[X-CoreOps]\nActivation=on-demand\n";

#[test]
fn timer_names_its_service() {
    let units = [
        unit_source("site-fetch.container", QuadletType::Container, ONESHOT),
        unit_source(
            "site-fetch.timer",
            QuadletType::Timer,
            "[Timer]\nOnActiveSec=1d\nUnit=site-fetch.service\n",
        ),
    ];
    assert_eq!(on_demand(&units), vec!["site-fetch.service"]);
}

#[test]
fn timer_without_unit_targets_its_same_stem_service() {
    let units = [
        unit_source("backup.container", QuadletType::Container, ONESHOT),
        unit_source("backup.timer", QuadletType::Timer, "[Timer]\nOnCalendar=daily\n"),
    ];
    assert_eq!(on_demand(&units), vec!["backup.service"]);
}

#[test]
fn path_unit_names_its_service_with_spaces_around_the_equals_sign() {
    let units = [
        unit_source("import.container", QuadletType::Container, ONESHOT),
        unit_source(
            "inbox.path",
            QuadletType::Path,
            "[Path]\nPathChanged=/srv/inbox\nUnit = import.service\n",
        ),
    ];
    assert_eq!(on_demand(&units), vec!["import.service"]);
}

#[test]
fn explicit_marker_makes_a_container_on_demand() {
    let units = [unit_source("site-deploy.container", QuadletType::Container, MARKED)];
    assert_eq!(on_demand(&units), vec!["site-deploy.service"]);
}

#[test]
fn template_timer_makes_nothing_on_demand() {
    let units = [
        unit_source("backup.container", QuadletType::Container, ONESHOT),
        unit_source("backup@.timer", QuadletType::Timer, "[Timer]\nOnCalendar=daily\n"),
    ];
    assert!(on_demand(&units).is_empty());
}

#[test]
fn timer_target_outside_desired_state_is_ignored() {
    let units = [
        unit_source("site-fetch.container", QuadletType::Container, ONESHOT),
        unit_source(
            "site-fetch.timer",
            QuadletType::Timer,
            "[Timer]\nUnit=site-build@main.service\n",
        ),
    ];
    assert!(on_demand(&units).is_empty());
}

#[test]
fn unit_outside_the_timer_section_does_not_count() {
    let units = [
        unit_source("backup.container", QuadletType::Container, ONESHOT),
        unit_source("other.container", QuadletType::Container, ONESHOT),
        // `Unit=` under [Install] is not the timer target, so the default
        // `<stem>.service` applies.
        unit_source(
            "backup.timer",
            QuadletType::Timer,
            "[Timer]\nOnCalendar=daily\n\n[Install]\nUnit=other.service\n",
        ),
    ];
    assert_eq!(on_demand(&units), vec!["backup.service"]);
}

#[test]
fn commented_out_unit_does_not_count() {
    let units = [
        unit_source("backup.container", QuadletType::Container, ONESHOT),
        unit_source("other.container", QuadletType::Container, ONESHOT),
        unit_source(
            "backup.timer",
            QuadletType::Timer,
            "[Timer]\n# Unit=other.service\n; Unit=other.service\nOnCalendar=daily\n",
        ),
    ];
    assert_eq!(on_demand(&units), vec!["backup.service"]);
}

#[test]
fn last_unit_assignment_wins() {
    let units = [
        unit_source("first.container", QuadletType::Container, ONESHOT),
        unit_source("second.container", QuadletType::Container, ONESHOT),
        unit_source(
            "jobs.timer",
            QuadletType::Timer,
            "[Timer]\nUnit=first.service\nUnit=second.service\n",
        ),
    ];
    assert_eq!(on_demand(&units), vec!["second.service"]);
}

#[test]
fn marker_on_a_template_container_has_no_effect() {
    let units = [unit_source("site-build@.container", QuadletType::Container, MARKED)];
    assert!(on_demand(&units).is_empty());
}

const NATIVE_ONESHOT: &str = "[Service]\nType=oneshot\nExecStart=/usr/bin/true\n";
const NATIVE_MARKED: &str =
    "[Service]\nType=oneshot\nExecStart=/usr/bin/true\n\n[X-CoreOps]\nActivation=on-demand\n";

#[test]
fn timer_names_a_native_service() {
    let units = [
        unit_source("cleanup.service", QuadletType::Service, NATIVE_ONESHOT),
        unit_source(
            "cleanup.timer",
            QuadletType::Timer,
            "[Timer]\nOnBootSec=1h\nUnit=cleanup.service\n",
        ),
    ];
    assert_eq!(on_demand(&units), vec!["cleanup.service"]);
}

#[test]
fn explicit_marker_makes_a_native_service_on_demand() {
    let units = [unit_source("rotate.service", QuadletType::Service, NATIVE_MARKED)];
    assert_eq!(on_demand(&units), vec!["rotate.service"]);
}

#[test]
fn marker_on_a_native_template_service_has_no_effect() {
    let units = [unit_source("backup@.service", QuadletType::Service, NATIVE_MARKED)];
    assert!(on_demand(&units).is_empty());
}

#[test]
fn on_demand_native_service_is_verified_by_its_last_run() {
    let verify = |state: UnitActiveState, result: &str| {
        let desired =
            desired_state(vec![unit_source("rotate.service", QuadletType::Service, NATIVE_MARKED)]);
        let unit = ObservedUnit {
            unit_name: "rotate.service".to_string(),
            active_state: state,
            enabled_state: EnabledState::Disabled,
            load_state: Some("loaded".to_string()),
            unit_file_state: None,
            result: Some(result.to_string()),
        };
        let results = verify_state(&desired, &observed_state(vec![unit]));
        assert_eq!(results.len(), 1, "{results:?}");
        results.into_iter().next().unwrap()
    };
    let passed = verify(UnitActiveState::Inactive, "success");
    assert_eq!(passed.status, VerificationStatus::Success, "{passed:?}");
    let failed = verify(UnitActiveState::Failed, "exit-code");
    assert_eq!(failed.status, VerificationStatus::Failure);
    assert_eq!(failed.details.as_deref(), Some("last run failed: exit-code"));
}

fn on_demand_unit(state: UnitActiveState, load: &str, result: Option<&str>) -> ObservedUnit {
    ObservedUnit {
        unit_name: "site-fetch.service".to_string(),
        active_state: state,
        enabled_state: EnabledState::Disabled,
        load_state: Some(load.to_string()),
        unit_file_state: None,
        result: result.map(str::to_string),
    }
}

fn verify_site_fetch(contents: &str, unit: ObservedUnit) -> VerificationResult {
    let desired = desired_state(vec![unit_source(
        "site-fetch.container",
        QuadletType::Container,
        contents,
    )]);
    let results = verify_state(&desired, &observed_state(vec![unit]));
    assert_eq!(results.len(), 1, "{results:?}");
    results.into_iter().next().unwrap()
}

#[test]
fn on_demand_unit_inactive_after_success_passes() {
    let result = verify_site_fetch(
        MARKED,
        on_demand_unit(UnitActiveState::Inactive, "loaded", Some("success")),
    );
    assert_eq!(result.status, VerificationStatus::Success, "{result:?}");
}

#[test]
fn on_demand_unit_running_passes() {
    // `activating` maps to Inactive in observation.
    let result = verify_site_fetch(
        MARKED,
        on_demand_unit(UnitActiveState::Inactive, "loaded", Some("success")),
    );
    assert_eq!(result.status, VerificationStatus::Success, "{result:?}");
    let result = verify_site_fetch(
        MARKED,
        on_demand_unit(UnitActiveState::Active, "loaded", Some("success")),
    );
    assert_eq!(result.status, VerificationStatus::Success, "{result:?}");
}

#[test]
fn on_demand_unit_with_failed_last_run_fails() {
    let result = verify_site_fetch(
        MARKED,
        on_demand_unit(UnitActiveState::Failed, "loaded", Some("exit-code")),
    );
    assert_eq!(result.status, VerificationStatus::Failure);
    assert_eq!(result.details.as_deref(), Some("last run failed: exit-code"));
}

#[test]
fn on_demand_unit_not_loaded_fails_as_not_found() {
    let result = verify_site_fetch(
        MARKED,
        on_demand_unit(UnitActiveState::Inactive, "not-found", Some("success")),
    );
    assert_eq!(result.status, VerificationStatus::Failure);
    assert_eq!(result.details.as_deref(), Some("unit not found"));
}

#[test]
fn ordinary_container_inactive_after_success_still_fails() {
    let result = verify_site_fetch(
        ONESHOT,
        on_demand_unit(UnitActiveState::Inactive, "loaded", Some("success")),
    );
    assert_eq!(result.status, VerificationStatus::Failure);
    assert_eq!(result.details.as_deref(), Some("unit not active: Inactive"));
}

#[test]
fn reconcile_apply_does_not_recover_a_failed_on_demand_unit() {
    use core_ops::core::reconcile::{reconcile_apply, ReconcileDependencies};
    use core_ops::core::types::{PlanActionType, RunStatus};
    use std::cell::RefCell;

    let desired = desired_state(vec![unit_source(
        "site-deploy.container",
        QuadletType::Container,
        MARKED,
    )]);
    let mut observed = observed_state(vec![ObservedUnit {
        unit_name: "site-deploy.service".to_string(),
        active_state: UnitActiveState::Failed,
        enabled_state: EnabledState::Disabled,
        load_state: Some("loaded".to_string()),
        unit_file_state: None,
        result: Some("exit-code".to_string()),
    }]);
    observed.workloads = desired.workloads.clone();
    let applied = RefCell::new(Vec::new());
    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| Ok(desired.clone()),
        read_observed: &|_| Ok(observed.clone()),
        apply_plan: &|plan, _| {
            applied.borrow_mut().extend(plan.actions.clone());
            Ok(())
        },
    };

    let result = reconcile_apply(&deps).expect("reconcile");

    assert!(
        !result
            .plan
            .actions
            .iter()
            .any(|action| action.action_type == PlanActionType::StartUnit),
        "{:?}",
        result.plan.actions
    );
    assert!(applied.borrow().is_empty(), "{:?}", applied.borrow());
    assert_eq!(result.run.status, RunStatus::Failure);
    let failure = result
        .verification_results
        .iter()
        .find(|r| r.target == "site-deploy.container")
        .expect("verification result");
    assert_eq!(failure.status, VerificationStatus::Failure);
    assert_eq!(failure.details.as_deref(), Some("last run failed: exit-code"));
}

#[test]
fn reconcile_apply_does_not_recover_an_inactive_on_demand_native_service() {
    use core_ops::core::reconcile::{reconcile_apply, ReconcileDependencies};
    use core_ops::core::types::PlanActionType;
    use std::cell::RefCell;

    let desired = desired_state(vec![
        unit_source("cleanup.service", QuadletType::Service, NATIVE_ONESHOT),
        unit_source(
            "cleanup.timer",
            QuadletType::Timer,
            "[Timer]\nOnBootSec=1h\nUnit=cleanup.service\n",
        ),
    ]);
    let unit = |name: &str, state: UnitActiveState| ObservedUnit {
        unit_name: name.to_string(),
        active_state: state,
        enabled_state: EnabledState::Disabled,
        load_state: Some("loaded".to_string()),
        unit_file_state: None,
        result: Some("success".to_string()),
    };
    let mut observed = observed_state(vec![
        unit("cleanup.service", UnitActiveState::Inactive),
        unit("cleanup.timer", UnitActiveState::Active),
    ]);
    observed.workloads = desired.workloads.clone();
    let applied = RefCell::new(Vec::new());
    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| Ok(desired.clone()),
        read_observed: &|_| Ok(observed.clone()),
        apply_plan: &|plan, _| {
            applied.borrow_mut().extend(plan.actions.clone());
            Ok(())
        },
    };

    let result = reconcile_apply(&deps).expect("reconcile");

    assert!(
        !result.plan.actions.iter().any(|action| matches!(
            action.action_type,
            PlanActionType::StartUnit | PlanActionType::RestartUnit
        )),
        "{:?}",
        result.plan.actions
    );
    let service = result
        .verification_results
        .iter()
        .find(|r| r.target == "cleanup.service")
        .expect("verification result");
    assert_eq!(service.status, VerificationStatus::Success, "{service:?}");
}

// ── Enablement verification (unit-activation) ──

const INSTALLED_TIMER: &str =
    "[Timer]\nOnBootSec=1h\nUnit=site-fetch.service\n\n[Install]\nWantedBy=timers.target\n";

fn native_workload(unit: &str, quadlet_type: QuadletType, contents: &str) -> Workload {
    Workload {
        quadlet_contents: contents.to_string(),
        ..workload(unit.rsplit_once('.').map_or(unit, |(stem, _)| stem), quadlet_type, unit)
    }
}

fn native_unit(unit: &str, active_state: UnitActiveState, unit_file_state: &str) -> ObservedUnit {
    ObservedUnit {
        unit_name: unit.to_string(),
        active_state,
        enabled_state: EnabledState::Disabled,
        load_state: Some("loaded".to_string()),
        unit_file_state: Some(unit_file_state.to_string()),
        result: Some("success".to_string()),
    }
}

fn verify_one(workload: Workload, unit: ObservedUnit) -> VerificationResult {
    let results = verify_state(&desired_state(vec![workload]), &observed_state(vec![unit]));
    assert_eq!(results.len(), 1, "{results:?}");
    results.into_iter().next().expect("result")
}

#[test]
fn installable_timer_disabled_out_of_band_fails_not_enabled() {
    let result = verify_one(
        native_workload("site-fetch.timer", QuadletType::Timer, INSTALLED_TIMER),
        native_unit("site-fetch.timer", UnitActiveState::Active, "disabled"),
    );
    assert_eq!(result.status, VerificationStatus::Failure);
    assert_eq!(result.details.as_deref(), Some("unit not enabled: disabled"));
}

#[test]
fn installable_enabled_timer_passes() {
    let result = verify_one(
        native_workload("site-fetch.timer", QuadletType::Timer, INSTALLED_TIMER),
        native_unit("site-fetch.timer", UnitActiveState::Active, "enabled"),
    );
    assert_eq!(result.status, VerificationStatus::Success, "{result:?}");
}

#[test]
fn masked_installable_socket_fails_masked_whatever_its_activity() {
    let contents = "[Socket]\nListenStream=80\n\n[Install]\nWantedBy=sockets.target\n";
    for active_state in [UnitActiveState::Active, UnitActiveState::Inactive] {
        let result = verify_one(
            native_workload("web.socket", QuadletType::Socket, contents),
            native_unit("web.socket", active_state.clone(), "masked"),
        );
        assert_eq!(result.status, VerificationStatus::Failure);
        assert_eq!(result.details.as_deref(), Some("unit masked"), "{active_state:?}");
    }
}

#[test]
fn active_static_unit_without_an_install_section_passes() {
    let result = verify_one(
        native_workload("inbox.path", QuadletType::Path, "[Path]\nPathChanged=/srv/inbox\n"),
        native_unit("inbox.path", UnitActiveState::Active, "static"),
    );
    assert_eq!(result.status, VerificationStatus::Success, "{result:?}");
}

#[test]
fn inactive_disabled_timer_keeps_its_activity_failure() {
    let result = verify_one(
        native_workload("site-fetch.timer", QuadletType::Timer, INSTALLED_TIMER),
        native_unit("site-fetch.timer", UnitActiveState::Inactive, "disabled"),
    );
    assert_eq!(result.status, VerificationStatus::Failure);
    assert_eq!(result.details.as_deref(), Some("unit not active: Inactive"));
}

#[test]
fn reconcile_apply_keeps_blocked_workloads_out_of_apply() {
    use core_ops::core::reconcile::{reconcile_apply, ReconcileDependencies};
    use core_ops::core::types::PlanActionType;
    use std::cell::RefCell;

    let desired = desired_state(vec![workload(
        "alpha",
        QuadletType::Container,
        "alpha.container",
    )]);
    let mut observed = observed_state(Vec::new());
    observed.workloads = vec![workload("srv-data", QuadletType::Mount, "srv-data.mount")];
    observed.foreign.blocked.insert(
        "alpha.container".to_string(),
        "shadowed by /etc/containers/systemd/alpha.container; rerun with --adopt".to_string(),
    );
    let applied = RefCell::new(None);
    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| Ok(desired.clone()),
        read_observed: &|_| Ok(observed.clone()),
        apply_plan: &|plan, desired| {
            *applied.borrow_mut() = Some((plan.actions.clone(), desired.workloads.clone()));
            Ok(())
        },
    };

    reconcile_apply(&deps).expect("reconcile");

    let (actions, workloads) = applied.into_inner().expect("apply ran");
    assert!(
        actions.iter().any(|a| a.action_type == PlanActionType::RemoveQuadlet
            && a.target == "srv-data.mount"),
        "{actions:?}"
    );
    assert!(workloads.is_empty(), "{workloads:?}");
}
