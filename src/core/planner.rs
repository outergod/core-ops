use crate::core::boundaries::enforce_plan_boundaries;
use crate::core::diff::{diff_normalized_snapshots, diff_workloads};
use crate::core::errors::{CoreError, ValidationError};
use crate::core::evaluate::dependency_refs_for_workload_state;
use crate::core::types::{
    ActivatedService, ActivatedServiceDisposition, DependencyEdgeKind, DependencyEdgeView, DependencyRelation, DesiredState,
    DeterministicActionClass, DeterministicPlannedAction, DeterministicReconciliationPlan,
    DiffItem, DiffKind, FailureClass, GeneratedUnitSet, ManagedObjectKind, ManagedObjectRef,
    MountDeclaration, MountDependency, NormalizedSnapshot, ObservedState, PlanAction,
    PlanActionType, QuadletType, ReconciliationPlan, SafetyCheck, SemanticDependencyEdge,
    SemanticDependencyGraph, SemanticDependencyNode, ServiceDependencyEdit,
    TemplateInstanceDisposition, TemplateInstanceNote, UnitActiveState, VerificationResult,
    VerificationStatus, Workload,
};
use crate::core::unit::{
    is_installable_unit, is_native_unit_type, is_service_like, is_template_unit_file,
    systemd_unit_for_quadlet_file,
};
use crate::core::validation::{detect_semantic_dependency_cycle, validate_desired_state};
use crate::core::verify::{
    effective_socket_target_service, on_demand_units, on_demand_workload_units,
    socket_accepts_connections, ON_DEMAND_FAILURE_PREFIX,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

/// Plans with the default template instance handling: running instances of a
/// changed template keep their old definition.
pub fn plan(
    desired: &DesiredState,
    observed: &ObservedState,
) -> Result<ReconciliationPlan, CoreError> {
    plan_with_instance_restarts(desired, observed, false)
}

pub fn plan_with_instance_restarts(
    desired: &DesiredState,
    observed: &ObservedState,
    restart_template_instances: bool,
) -> Result<ReconciliationPlan, CoreError> {
    validate_desired_state(desired).map_err(map_validation_error)?;
    let instance_dispositions =
        template_instance_dispositions(desired, observed, restart_template_instances);

    let mut diffs = diff_workloads(&desired.workloads, &observed.workloads);
    // A shadowed artifact gets no action at all; the unit runs from the
    // shadowing file (quadlet-artifacts/Shadowed artifacts are blocked).
    diffs.retain(|diff| !observed.foreign.blocked.contains_key(&diff.name));
    order_diffs(&mut diffs);
    let mut actions = Vec::new();
    let prepared_paths = desired
        .mount_declarations
        .iter()
        .filter_map(|mount| {
            mount
                .prepared_path
                .as_ref()
                .filter(|prepared| prepared.create_if_missing)
                .map(|prepared| (mount.mount_unit_name(), prepared.path.clone()))
        })
        .collect::<std::collections::BTreeMap<_, _>>();

    let socket_stems = desired_socket_stems(&desired.workloads);
    let service_stems = desired_service_stems(&desired.workloads);
    let automount_stems = desired_automount_stems(&desired.workloads);
    let mut per_diff = Vec::with_capacity(diffs.len());
    for diff in &diffs {
        let mut diff_actions = actions_for_diff(
            diff,
            prepared_paths.get(&diff.name).map(String::as_str),
            &socket_stems,
            &service_stems,
            &automount_stems,
        );
        let mut entry = Vec::new();
        if diff.kind == DiffKind::Remove {
            // Running instances stop before their template file goes away.
            entry = instance_actions(
                &instance_dispositions,
                &diff.name,
                TemplateInstanceDisposition::Stop,
                PlanActionType::StopUnit,
            );
        }
        entry.append(&mut diff_actions);
        per_diff.push(entry);
    }
    let socket_service_actions =
        socket_restart_sequence(&diffs, &mut per_diff, desired, observed);
    actions.extend(per_diff.into_iter().flatten());
    actions.extend(socket_service_actions.iter().cloned());

    // Dependent-restart pass: schedule RestartUnit for containers whose config
    // files changed, were added (when container already running), or were removed.
    let config_diffs: Vec<(&DiffKind, &str)> = diffs
        .iter()
        .filter(|diff| {
            matches!(diff.kind, DiffKind::Add | DiffKind::Change | DiffKind::Remove)
                && diff
                    .desired
                    .as_ref()
                    .or(diff.observed.as_ref())
                    .map(|w| w.quadlet_type == QuadletType::ConfigFile)
                    .unwrap_or(false)
        })
        .map(|diff| (&diff.kind, diff.name.as_str()))
        .collect();

    if !config_diffs.is_empty() {
        // For Add: only restart containers that are currently active (running).
        // Keying off observed.units (runtime state) prevents RestartUnit from
        // unintentionally starting services that were intentionally stopped.
        let observed_active_units: HashSet<&str> = observed
            .units
            .iter()
            .filter(|u| u.active_state == UnitActiveState::Active)
            .map(|u| u.unit_name.as_str())
            .collect();
        // Normalise to runtime names so that RestartUnit actions emitted by
        // actions_for_diff (which may use runtime names such as "app.service"
        // for socket-activated containers) match the runtime_name key we
        // compute below for workloads.
        // A service the socket service pass starts again after its stop
        // counts as restarted (reconciliation/Config restart deduplication).
        let mut already_restarted: HashSet<String> = actions
            .iter()
            .filter(|a| a.action_type == PlanActionType::RestartUnit)
            .chain(socket_service_actions.iter())
            .map(|a| systemd_unit_for_quadlet_file(&a.target))
            .collect();

        for (kind, config_name) in &config_diffs {
            for workload in workloads_referencing_config(desired, kind, config_name) {
                // Gate on observed runtime active state for all diff kinds.
                // observed.units stores runtime names via systemd_unit_for_quadlet_file
                // (e.g. app.container → app.service), so convert before lookup.
                // This prevents RestartUnit from starting intentionally stopped services
                // on Change and Remove, and avoids unnecessary restarts in mixed plans.
                let runtime_name = systemd_unit_for_quadlet_file(&workload.systemd_unit_name);
                let should_restart = observed_active_units.contains(runtime_name.as_str());
                if should_restart && !already_restarted.contains(runtime_name.as_str()) {
                    actions.push(action(PlanActionType::RestartUnit, &runtime_name));
                    already_restarted.insert(runtime_name.clone());
                }
            }
        }
    }

    apply_foreign_quadlet_actions(&mut actions, &observed.foreign);

    // Activation guards (unit-activation/Template activation guard and
    // On-demand activation guard): whichever rule scheduled it, a template
    // unit is never started, stopped, restarted, enabled or disabled, and an
    // on-demand unit is never started or restarted, except when the socket
    // service pass starts it again after this plan stopped it.
    let on_demand = on_demand_workload_units(&desired.workloads);
    actions.retain(|action| {
        !is_template_activation(action) && !is_on_demand_activation(action, &on_demand)
    });

    // Opt-in instance restarts run after every write and reload.
    for template in instance_dispositions.keys() {
        let restarts = instance_actions(
            &instance_dispositions,
            template,
            TemplateInstanceDisposition::Restart,
            PlanActionType::RestartUnit,
        );
        actions.extend(restarts);
    }

    let plan_id = format!(
        "plan:{}:{}",
        desired.revision_id,
        observed
            .observed_revision_id
            .clone()
            .unwrap_or_else(|| "none".to_string())
    );

    let plan = ReconciliationPlan {
        plan_id,
        desired_revision_id: desired.revision_id.clone(),
        observed_revision_id: observed.observed_revision_id.clone(),
        actions,
        safety_checks: vec![
            SafetyCheck::BoundariesDeclared,
            SafetyCheck::SupportedQuadletTypes,
            SafetyCheck::DeterministicPlan,
        ],
        expected_outcomes: vec!["observed state converges to desired state".to_string()],
    };

    enforce_plan_boundaries(&plan)?;
    Ok(plan)
}

/// Precondition prefix naming the plan entry an action reports to when its
/// target is a host path or runtime unit rather than the entry's own name
/// (`reports to alpha.container`), as for adoption and leftover removal.
pub const ENTRY_PRECONDITION: &str = "reports to ";

/// Adoption and leftover removal (quadlet-artifacts/Adoption of top-level
/// files, Leftovers of earlier releases). An adopted artifact is observed
/// through its top-level file, so the diff already plans a rewrite and
/// restart when contents differ; here the top-level file's deletion is added,
/// and for equal contents the write and reload too, without a restart. A
/// leftover's removal and stop are pointed at its top-level file and runtime
/// unit. Any action left targeting a blocked artifact, such as a
/// config-driven restart, is dropped.
fn apply_foreign_quadlet_actions(
    actions: &mut Vec<PlanAction>,
    foreign: &crate::core::types::ForeignQuadlets,
) {
    let blocked_units: HashSet<String> = foreign
        .blocked
        .keys()
        .map(|name| systemd_unit_for_quadlet_file(name))
        .collect();
    actions.retain(|action| {
        !foreign.blocked.contains_key(&action.target) && !blocked_units.contains(&action.target)
    });

    for (name, path) in &foreign.adopted {
        let remove = reporting_action(PlanActionType::RemoveQuadlet, path, name);
        match actions.iter().position(|action| {
            action.action_type == PlanActionType::WriteQuadlet && &action.target == name
        }) {
            Some(index) => actions.insert(index + 1, remove),
            None => {
                actions.push(action(PlanActionType::WriteQuadlet, name));
                actions.push(remove);
                actions.push(action(PlanActionType::ReloadSystemd, name));
            }
        }
    }

    for (name, path) in &foreign.leftovers {
        for action in actions.iter_mut().filter(|action| &action.target == name) {
            match action.action_type {
                PlanActionType::RemoveQuadlet => {
                    *action = reporting_action(PlanActionType::RemoveQuadlet, path, name);
                }
                PlanActionType::StopUnit => {
                    *action = reporting_action(
                        PlanActionType::StopUnit,
                        &systemd_unit_for_quadlet_file(name),
                        name,
                    );
                }
                _ => {}
            }
        }
    }

    for (name, path) in &foreign.leftover_copies {
        let remove = reporting_action(PlanActionType::RemoveQuadlet, path, name);
        match actions.iter().position(|action| {
            action.action_type == PlanActionType::RemoveQuadlet && &action.target == name
        }) {
            Some(index) => actions.insert(index + 1, remove),
            None => actions.push(remove),
        }
    }
}

fn reporting_action(action_type: PlanActionType, target: &str, entry: &str) -> PlanAction {
    let mut action = action(action_type, target);
    action
        .preconditions
        .push(format!("{ENTRY_PRECONDITION}{entry}"));
    action
}

/// Precondition prefix marking a stop, start or restart of the service a
/// changed socket activates (quadlet-artifacts/Socket start and restart
/// sequence); the rest names the plan entry whose diff carries it
/// (`activated service for traefik.socket`). A stop carries one per entry.
pub const SOCKET_SERVICE_PRECONDITION: &str = "activated service for ";

/// quadlet-artifacts/Socket start and restart sequence and Socket restart
/// ordering. Leaves exactly one start or restart per created or changed
/// socket, in the first diff that carries one; stops each active service of
/// those sockets in that diff, right before the socket action; and returns
/// the socket service pass, which starts or restarts each such service once
/// after all diff actions. Starts and restarts of those services are dropped
/// from container and created-socket diffs and moved into the pass.
fn socket_restart_sequence(
    diffs: &[DiffItem],
    per_diff: &mut [Vec<PlanAction>],
    desired: &DesiredState,
    observed: &ObservedState,
) -> Vec<PlanAction> {
    let diff_type = |diff: &DiffItem| {
        diff.desired
            .as_ref()
            .or(diff.observed.as_ref())
            .map(|workload| workload.quadlet_type.clone())
    };
    let is_socket_action = |action: &PlanAction, socket: &str| {
        matches!(
            action.action_type,
            PlanActionType::StartUnit | PlanActionType::RestartUnit
        ) && action.target == socket
    };

    // Socket set: socket unit -> index of the diff that carries its single
    // start or restart (the first in plan order).
    let mut carriers: Vec<(String, usize)> = Vec::new();
    for (index, diff) in diffs.iter().enumerate() {
        let socket = match diff_type(diff) {
            Some(QuadletType::Socket) if diff.kind != DiffKind::Remove => diff.name.clone(),
            Some(QuadletType::SocketDropIn) => match socket_unit_from_dropin_name(&diff.name) {
                Some(socket) => socket,
                None => continue,
            },
            _ => continue,
        };
        if carriers.iter().any(|(known, _)| *known == socket) {
            continue;
        }
        if per_diff[index]
            .iter()
            .any(|action| is_socket_action(action, &socket))
        {
            carriers.push((socket, index));
        }
    }
    for (socket, carrier) in &carriers {
        for (index, actions) in per_diff.iter_mut().enumerate() {
            if index != *carrier {
                actions.retain(|action| !is_socket_action(action, socket));
            }
        }
    }

    // Services those sockets activate, resolved on desired state, in the
    // plan order of their first carrier. An accepting socket activates no
    // shared service (quadlet-artifacts/Accepting sockets activate no shared
    // service), so it only gets its own start or restart. A template socket
    // is never started, so it brackets nothing either: the activation guard
    // would drop its socket action but keep a stop and start of a
    // non-template `Service=` target.
    let created_sockets: HashSet<&str> = diffs
        .iter()
        .filter(|diff| diff.kind == DiffKind::Add && diff_type(diff) == Some(QuadletType::Socket))
        .map(|diff| diff.name.as_str())
        .collect();
    let mut services: Vec<(String, Vec<usize>)> = Vec::new();
    for (socket, carrier) in &carriers {
        let Some(workload) = desired.workloads.iter().find(|workload| {
            workload.quadlet_type == QuadletType::Socket && workload.systemd_unit_name == *socket
        }) else {
            continue;
        };
        if is_template_unit_file(socket)
            || socket_accepts_connections(workload, &desired.workloads)
        {
            continue;
        }
        let service = effective_socket_target_service(workload, &desired.workloads);
        match services.iter_mut().find(|(known, _)| *known == service) {
            Some((_, list)) => list.push(*carrier),
            None => services.push((service, vec![*carrier])),
        }
    }

    let mut pass = Vec::new();
    for (service, service_carriers) in &services {
        // Moved starts: the service's own container diff and created-socket
        // diffs no longer start or restart it before the socket action.
        let mut restart = false;
        let mut start = false;
        for (diff, actions) in diffs.iter().zip(per_diff.iter_mut()) {
            let moves = match diff_type(diff) {
                Some(ref quadlet_type) if is_service_like(quadlet_type) => true,
                Some(QuadletType::Socket) => created_sockets.contains(diff.name.as_str()),
                _ => false,
            };
            if !moves {
                continue;
            }
            actions.retain(|action| {
                let moved = systemd_unit_for_quadlet_file(&action.target) == *service;
                match action.action_type {
                    PlanActionType::RestartUnit if moved => restart = true,
                    PlanActionType::StartUnit if moved => start = true,
                    _ => return true,
                }
                false
            });
        }

        let active = observed.units.iter().any(|unit| {
            unit.unit_name == *service && unit.active_state == UnitActiveState::Active
        });
        let mut preconditions = Vec::new();
        if active {
            let entries = service_carriers
                .iter()
                .map(|carrier| format!("{SOCKET_SERVICE_PRECONDITION}{}", diffs[*carrier].name))
                .collect::<Vec<_>>();
            let first = service_carriers[0];
            let socket = &carriers
                .iter()
                .find(|(_, carrier)| *carrier == first)
                .expect("carrier of a resolved service")
                .0;
            let position = per_diff[first]
                .iter()
                .position(|action| is_socket_action(action, socket))
                .expect("carrier holds its socket action");
            per_diff[first].insert(
                position,
                PlanAction {
                    action_type: PlanActionType::StopUnit,
                    target: service.clone(),
                    preconditions: entries.clone(),
                    postconditions: Vec::new(),
                },
            );
            preconditions = entries.into_iter().take(1).collect();
        }
        let action_type = if restart {
            PlanActionType::RestartUnit
        } else if active || start {
            PlanActionType::StartUnit
        } else {
            continue;
        };
        pass.push(PlanAction {
            action_type,
            target: service.clone(),
            preconditions,
            postconditions: Vec::new(),
        });
    }
    pass
}

/// Desired workloads whose contents reference the config file `config_name`
/// (`EnvironmentFile=` path, `Volume=` source equal to it or a parent).
fn workloads_referencing_config<'a>(
    desired: &'a DesiredState,
    kind: &DiffKind,
    config_name: &str,
) -> Vec<&'a Workload> {
    // For Remove: the config path is absent from desired.managed_config_paths,
    // so dependency_refs_for_workload_state would miss it. Augment a clone of
    // desired with the removed path so the full dependency parser (EnvironmentFile=,
    // Volume= roots, etc.) can resolve the dependency correctly.
    let augmented_desired;
    let effective_desired = if matches!(kind, DiffKind::Remove) {
        augmented_desired = {
            let mut d = desired.clone();
            d.managed_config_paths.push(config_name.to_string());
            d
        };
        &augmented_desired
    } else {
        desired
    };
    desired
        .workloads
        .iter()
        .filter(|workload| {
            dependency_refs_for_workload_state(effective_desired, workload)
                .iter()
                .any(|dependency| dependency == config_name)
        })
        .collect()
}

fn is_template_activation(action: &PlanAction) -> bool {
    matches!(
        action.action_type,
        PlanActionType::StartUnit
            | PlanActionType::RestartUnit
            | PlanActionType::StopUnit
            | PlanActionType::EnableUnit
            | PlanActionType::DisableUnit
    ) && is_template_unit_file(&systemd_unit_for_quadlet_file(&action.target))
}

fn is_on_demand_activation(action: &PlanAction, on_demand: &BTreeSet<String>) -> bool {
    matches!(
        action.action_type,
        PlanActionType::StartUnit | PlanActionType::RestartUnit
    ) && on_demand.contains(&systemd_unit_for_quadlet_file(&action.target))
        && !action
            .preconditions
            .iter()
            .any(|condition| condition.starts_with(SOCKET_SERVICE_PRECONDITION))
}

/// What happens to each running template instance: `stop` for a removed
/// template, and `keeps_old_definition` (or `restart` when requested) for a
/// changed template or a desired template that references an added, changed
/// or removed config file. Keyed by template file name; templates without
/// running instances and volume templates are absent.
pub fn template_instance_dispositions(
    desired: &DesiredState,
    observed: &ObservedState,
    restart_template_instances: bool,
) -> BTreeMap<String, Vec<TemplateInstanceNote>> {
    let changed = if restart_template_instances {
        TemplateInstanceDisposition::Restart
    } else {
        TemplateInstanceDisposition::KeepsOldDefinition
    };
    let mut affected = BTreeMap::new();
    for diff in diff_workloads(&desired.workloads, &observed.workloads) {
        let Some(quadlet_type) = diff
            .desired
            .as_ref()
            .or(diff.observed.as_ref())
            .map(|workload| workload.quadlet_type.clone())
        else {
            continue;
        };
        if quadlet_type == QuadletType::ConfigFile {
            for workload in workloads_referencing_config(desired, &diff.kind, &diff.name) {
                if is_template_unit_file(&workload.systemd_unit_name)
                    && workload.quadlet_type != QuadletType::Volume
                {
                    affected
                        .entry(workload.systemd_unit_name.clone())
                        .or_insert(changed.clone());
                }
            }
        } else if is_template_unit_file(&diff.name) && quadlet_type != QuadletType::Volume {
            match diff.kind {
                DiffKind::Remove => {
                    affected.insert(diff.name.clone(), TemplateInstanceDisposition::Stop);
                }
                DiffKind::Change => {
                    affected.insert(diff.name.clone(), changed.clone());
                }
                DiffKind::Add => {}
            }
        }
    }
    affected
        .into_iter()
        // A blocked template's instances run from the foreign file.
        .filter(|(template, _)| !observed.foreign.blocked.contains_key(template))
        .filter_map(|(template, disposition)| {
            let units = observed.template_instances.get(&template)?;
            let notes = units
                .iter()
                .map(|unit| TemplateInstanceNote {
                    unit: unit.clone(),
                    disposition: disposition.clone(),
                })
                .collect::<Vec<_>>();
            (!notes.is_empty()).then_some((template, notes))
        })
        .collect()
}

fn instance_actions(
    dispositions: &BTreeMap<String, Vec<TemplateInstanceNote>>,
    template: &str,
    disposition: TemplateInstanceDisposition,
    action_type: PlanActionType,
) -> Vec<PlanAction> {
    dispositions
        .get(template)
        .into_iter()
        .flatten()
        .filter(|note| note.disposition == disposition)
        .map(|note| PlanAction {
            action_type: action_type.clone(),
            target: note.unit.clone(),
            preconditions: vec![format!("{TEMPLATE_INSTANCE_PRECONDITION}{template}")],
            postconditions: Vec::new(),
        })
        .collect()
}

/// Attaches each template's instance dispositions to its plan entry, so the
/// rendered plan shows exactly what the executable plan does to instances.
pub fn annotate_template_instances(
    plan: &mut DeterministicReconciliationPlan,
    dispositions: &BTreeMap<String, Vec<TemplateInstanceNote>>,
) {
    for action in &mut plan.actions {
        if let Some(notes) = dispositions.get(&action.object_id) {
            action.template_instances = notes.clone();
        }
    }
}

/// Attaches the socket restart sequence to the plan entry of every socket or
/// socket drop-in whose diff carries it (operator-output/Plan entry activated
/// service). Read from the executable plan after the activation guard, so it
/// never names a step the guard removed.
pub fn annotate_activated_services(
    plan: &mut DeterministicReconciliationPlan,
    executable: &ReconciliationPlan,
) {
    for stop in executable
        .actions
        .iter()
        .filter(|action| action.action_type == PlanActionType::StopUnit)
    {
        for entry in stop
            .preconditions
            .iter()
            .filter_map(|condition| condition.strip_prefix(SOCKET_SERVICE_PRECONDITION))
        {
            if let Some(action) = plan.actions.iter_mut().find(|a| a.object_id == entry) {
                action.activated_service = Some(ActivatedService {
                    unit: stop.target.clone(),
                    disposition: ActivatedServiceDisposition::StopStart,
                });
            }
        }
    }
}

/// Reasons and notes for files outside the Quadlet directory
/// (quadlet-artifacts/Shadowed artifacts are blocked, Foreign drop-ins are
/// reported, Adoption of top-level files, Leftovers of earlier releases).
/// Adoption and leftover reasons are also notes, so human output shows them.
pub fn annotate_foreign_quadlets(
    plan: &mut DeterministicReconciliationPlan,
    foreign: &crate::core::types::ForeignQuadlets,
) {
    for action in &mut plan.actions {
        let name = action.object_id.as_str();
        if let Some(cause) = foreign.blocked.get(name) {
            action.classification = DeterministicActionClass::Blocked;
            action.reason = cause.clone();
        }
        if let Some(path) = foreign.adopted.get(name) {
            let adopted = format!("adopted from {path}");
            if action.classification == DeterministicActionClass::NoOp {
                action.classification = DeterministicActionClass::Update;
                action.reason = adopted.clone();
            } else {
                action.reason = format!("{adopted}; {}", action.reason);
            }
            action.notes.push(adopted);
        }
        if foreign.leftovers.contains_key(name) {
            action.reason = LEFTOVER_REASON.to_string();
            action.notes.push(LEFTOVER_REASON.to_string());
        }
        if let Some(path) = foreign.leftover_copies.get(name) {
            action.notes.push(format!("also removes {path}"));
        }
        for path in foreign.dropins.get(name).into_iter().flatten() {
            action.notes.push(format!("modified by drop-in {path}"));
        }
    }
}

const LEFTOVER_REASON: &str = "left by an earlier core-ops release";

/// Precondition prefix marking an action on a running template instance; the
/// rest names the template file (`template instance of site-build@.container`).
pub const TEMPLATE_INSTANCE_PRECONDITION: &str = "template instance of ";

pub fn build_semantic_dependency_graph(snapshot: &NormalizedSnapshot) -> SemanticDependencyGraph {
    let mut nodes: Vec<SemanticDependencyNode> = snapshot
        .objects
        .iter()
        .map(|object| SemanticDependencyNode {
            object_id: object.object_id.clone(),
            object_kind: object.object_kind.clone(),
            ordering_key: object.object_id.clone(),
        })
        .collect();
    nodes.sort_by(|a, b| a.ordering_key.cmp(&b.ordering_key));

    let mut edges = Vec::new();
    for object in &snapshot.objects {
        for dep in &object.dependency_refs {
            edges.push(SemanticDependencyEdge {
                from_object_id: dep.clone(),
                to_object_id: object.object_id.clone(),
                edge_kind: DependencyEdgeKind::Explicit,
                reason: "declared dependency".to_string(),
            });
        }
    }
    edges.sort_by(|a, b| {
        (&a.from_object_id, &a.to_object_id, &a.reason).cmp(&(
            &b.from_object_id,
            &b.to_object_id,
            &b.reason,
        ))
    });

    SemanticDependencyGraph { nodes, edges }
}

pub fn managed_object_ref(object_id: &str, object_kind: &ManagedObjectKind) -> ManagedObjectRef {
    let name = object_id.to_string();
    let resource_type = resource_type_for_object(object_id, object_kind).to_string();
    let display_name = if let Some(path) = object_id.strip_prefix("config:") {
        path.trim_start_matches('/').to_string()
    } else if object_id.starts_with('/') {
        object_id.trim_start_matches('/').to_string()
    } else {
        object_id.to_string()
    };
    ManagedObjectRef {
        display_id: format!("{resource_type}/{display_name}"),
        resource_type,
        name,
    }
}

fn resource_type_for_object(object_id: &str, object_kind: &ManagedObjectKind) -> &'static str {
    match object_kind {
        ManagedObjectKind::RenderedArtifact => "config",
        ManagedObjectKind::Mount => "mount",
        ManagedObjectKind::Automount => "automount",
        ManagedObjectKind::GeneratedUnit => "service",
        ManagedObjectKind::QuadletResource => {
            if object_id.ends_with(".container") {
                "container"
            } else if object_id.ends_with(".volume") {
                "volume"
            } else if object_id.ends_with(".network") {
                "network"
            } else if object_id.ends_with(".socket") {
                "socket"
            } else if object_id.ends_with(".mount") {
                "mount"
            } else if object_id.ends_with(".automount") {
                "automount"
            } else if object_id.ends_with(".service") {
                "service"
            } else if object_id.starts_with('/') {
                "config"
            } else {
                "resource"
            }
        }
    }
}

pub fn object_kind_by_id(graph: &SemanticDependencyGraph) -> BTreeMap<&str, &ManagedObjectKind> {
    graph
        .nodes
        .iter()
        .map(|node| (node.object_id.as_str(), &node.object_kind))
        .collect()
}

pub fn direct_prerequisite_refs(
    graph: &SemanticDependencyGraph,
    object_id: &str,
) -> Vec<ManagedObjectRef> {
    let object_kinds = object_kind_by_id(graph);
    let mut refs = graph
        .edges
        .iter()
        .filter(|edge| edge.to_object_id == object_id)
        .filter_map(|edge| {
            object_kinds
                .get(edge.from_object_id.as_str())
                .map(|kind| managed_object_ref(&edge.from_object_id, kind))
        })
        .collect::<Vec<_>>();
    refs.sort_by(|a, b| a.display_id.cmp(&b.display_id));
    refs
}

pub fn dependent_refs(graph: &SemanticDependencyGraph, object_id: &str) -> Vec<ManagedObjectRef> {
    let object_kinds = object_kind_by_id(graph);
    let mut refs = graph
        .edges
        .iter()
        .filter(|edge| edge.from_object_id == object_id)
        .filter_map(|edge| {
            object_kinds
                .get(edge.to_object_id.as_str())
                .map(|kind| managed_object_ref(&edge.to_object_id, kind))
        })
        .collect::<Vec<_>>();
    refs.sort_by(|a, b| a.display_id.cmp(&b.display_id));
    refs
}

pub fn direct_and_transitive_prerequisite_refs(
    graph: &SemanticDependencyGraph,
    object_id: &str,
) -> (Vec<ManagedObjectRef>, Vec<ManagedObjectRef>) {
    let direct = direct_prerequisite_refs(graph, object_id);
    let object_kinds = object_kind_by_id(graph);
    let mut seen = BTreeSet::new();
    let mut pending = graph
        .edges
        .iter()
        .filter(|edge| edge.to_object_id == object_id)
        .map(|edge| edge.from_object_id.clone())
        .collect::<Vec<_>>();
    let direct_ids = direct
        .iter()
        .map(|item| item.name.clone())
        .collect::<BTreeSet<_>>();
    let mut transitive = Vec::new();

    while let Some(current) = pending.pop() {
        for edge in graph
            .edges
            .iter()
            .filter(|edge| edge.to_object_id == current)
        {
            if seen.insert(edge.from_object_id.clone())
                && !direct_ids.contains(&edge.from_object_id)
            {
                if let Some(kind) = object_kinds.get(edge.from_object_id.as_str()) {
                    transitive.push(managed_object_ref(&edge.from_object_id, kind));
                }
                pending.push(edge.from_object_id.clone());
            }
        }
    }

    transitive.sort_by(|a, b| a.display_id.cmp(&b.display_id));
    (direct, transitive)
}

pub fn dependency_edges_for_object(
    graph: &SemanticDependencyGraph,
    object_id: &str,
) -> Vec<DependencyEdgeView> {
    direct_prerequisite_refs(graph, object_id)
        .into_iter()
        .map(|object| DependencyEdgeView {
            relation: DependencyRelation::Prerequisite,
            object,
        })
        .collect()
}

pub fn plan_deterministic_reconciliation(
    desired: &NormalizedSnapshot,
    last_applied: Option<&NormalizedSnapshot>,
    actual: &NormalizedSnapshot,
) -> Result<DeterministicReconciliationPlan, CoreError> {
    plan_deterministic_reconciliation_with_runtime(desired, last_applied, actual, &[])
}

pub fn plan_deterministic_reconciliation_with_runtime(
    desired: &NormalizedSnapshot,
    last_applied: Option<&NormalizedSnapshot>,
    actual: &NormalizedSnapshot,
    verification_results: &[VerificationResult],
) -> Result<DeterministicReconciliationPlan, CoreError> {
    let graph = build_semantic_dependency_graph(desired);
    let graph_edges = graph
        .edges
        .iter()
        .map(|edge| (edge.from_object_id.clone(), edge.to_object_id.clone()))
        .collect::<Vec<_>>();
    detect_semantic_dependency_cycle(&graph_edges).map_err(map_validation_error)?;
    let mut drift_records = diff_normalized_snapshots(desired, last_applied, actual);
    let desired_map = index_normalized_objects(&desired.objects);
    let actual_map = index_normalized_objects(&actual.objects);
    let applied_map = last_applied
        .map(|snapshot| index_normalized_objects(&snapshot.objects))
        .unwrap_or_default();
    let runtime_variance_by_object = verification_results
        .iter()
        .filter(|result| result.status == VerificationStatus::Failure)
        .map(|result| (result.target.as_str(), result.details.as_deref()))
        .collect::<BTreeMap<_, _>>();
    let on_demand = on_demand_objects(desired);
    let desired_ids = ordered_desired_ids(&graph);
    let mut actions = Vec::new();
    for object_id in desired_ids {
        let desired_object = desired_map
            .get(object_id.as_str())
            .expect("desired object is present");
        let dependency_context = desired_object.dependency_refs.clone();
        let actual_object = actual_map.get(object_id.as_str());
        let applied_object = applied_map.get(object_id.as_str());
        let runtime_variance = runtime_variance_by_object
            .get(object_id.as_str())
            .copied()
            .flatten();
        let classification = if dependency_context
            .iter()
            .any(|dependency| !desired_map.contains_key(dependency.as_str()))
        {
            DeterministicActionClass::Blocked
        } else if actual_object.is_none() {
            DeterministicActionClass::Create
        } else if actual_object != Some(desired_object) {
            DeterministicActionClass::Update
        } else if runtime_variance.is_some() && !on_demand.contains(&object_id) {
            DeterministicActionClass::Recover
        } else {
            DeterministicActionClass::NoOp
        };
        // unit-activation/On-demand unit health: a failed on-demand unit is
        // never recovered, so it stays no_op and names its failed run.
        let reason = match runtime_variance {
            Some(details)
                if classification == DeterministicActionClass::NoOp
                    && on_demand.contains(&object_id) =>
            {
                on_demand_failure_reason(details)
            }
            _ => action_reason(
                desired_object,
                applied_object,
                actual_object,
                &dependency_context,
                runtime_variance,
            ),
        };
        actions.push(DeterministicPlannedAction {
            template_instances: Vec::new(),
            activated_service: None,
            object_id: object_id.clone(),
            classification,
            reason,
            dependency_context,
            semantic_diff: semantic_diff(desired_object, actual_object, applied_object),
            notes: Vec::new(),
        });
    }

    let mut changed_by_object = actions
        .iter()
        .map(|action| (action.object_id.clone(), action.classification.clone()))
        .collect::<BTreeMap<_, _>>();
    // Templates are exempt from both dependency-driven restart rules; their
    // running instances are reported as instance dispositions instead. So are
    // on-demand units, which the executable plan never restarts
    // (reconciliation/On-demand units get no restart classification).
    for action in &mut actions {
        if action.classification != DeterministicActionClass::NoOp
            || is_template_unit_file(&action.object_id)
            || on_demand.contains(&action.object_id)
        {
            continue;
        }
        if let Some(trigger) = restart_trigger_dependency(
            &action.dependency_context,
            &changed_by_object,
            &desired_map,
        ) {
            action.classification = DeterministicActionClass::Restart;
            action.reason = format!("restart required because {} changed", trigger);
            changed_by_object.insert(action.object_id.clone(), DeterministicActionClass::Restart);
        }
    }

    let delete_ids = ordered_delete_ids(actual, desired).map_err(map_validation_error)?;

    // Config-delete restart pass: a workload whose current desired quadlet contents
    // reference a config path that is now being deleted must be classified Restart.
    //
    // We scan desired_map.material_fields["contents"] directly rather than relying on
    // dependency_refs (which are filtered by managed_config_paths and thus omit the
    // removed path) or applied_map.dependency_refs (which may be stale — the workload
    // may have since been updated to drop the EnvironmentFile= reference, in which case
    // applied_map would still carry the old dep but the executable planner would not
    // emit a RestartUnit, causing plan/apply divergence).
    //
    // Scanning the desired contents is the same evidence the executable planner uses
    // (via the augmented-desired trick), so the two planners stay in sync regardless
    // of whether a baseline exists.
    let deleted_ids: std::collections::HashSet<&str> =
        delete_ids.iter().map(String::as_str).collect();
    for action in &mut actions {
        if action.classification != DeterministicActionClass::NoOp
            || is_template_unit_file(&action.object_id)
            || on_demand.contains(&action.object_id)
        {
            continue;
        }
        let trigger = desired_map
            .get(action.object_id.as_str())
            .and_then(|desired_obj| {
                deleted_ids
                    .iter()
                    .copied()
                    .find(|path| normalized_object_references_config(desired_obj, path))
            });

        if let Some(trigger) = trigger {
            action.classification = DeterministicActionClass::Restart;
            action.reason = format!("restart required because {} was removed", trigger);
            changed_by_object
                .insert(action.object_id.clone(), DeterministicActionClass::Restart);
        }
    }

    for object_id in delete_ids {
        actions.push(DeterministicPlannedAction {
            template_instances: Vec::new(),
            activated_service: None,
            object_id,
            classification: DeterministicActionClass::Delete,
            reason: "actual object is outside desired snapshot".to_string(),
            dependency_context: Vec::new(),
            semantic_diff: BTreeMap::new(),
            notes: Vec::new(),
        });
    }

    for action in &actions {
        // A failed on-demand unit is reported, never acted on
        // (reconciliation/Failed on-demand unit drift record).
        let auto_action = match action.classification {
            DeterministicActionClass::Recover => true,
            DeterministicActionClass::NoOp
                if on_demand.contains(&action.object_id)
                    && runtime_variance_by_object.contains_key(action.object_id.as_str()) =>
            {
                false
            }
            _ => continue,
        };
        if drift_records
            .iter()
            .any(|record| record.object_id == action.object_id)
        {
            continue;
        }
        drift_records.push(crate::core::types::StructuredDriftRecord {
            object_id: action.object_id.clone(),
            category: crate::core::types::DriftCategory::RuntimeVariance,
            comparison_basis: "runtime_verification".to_string(),
            auto_action,
            attention_required: true,
            details: action.reason.clone(),
        });
    }
    drift_records.sort_by(|a, b| a.object_id.cmp(&b.object_id));

    Ok(DeterministicReconciliationPlan {
        desired_revision_id: desired.revision_id.clone(),
        baseline_revision_id: last_applied.and_then(|snapshot| snapshot.revision_id.clone()),
        requested_repository: None,
        requested_ref: None,
        last_applied_requested_repository: None,
        last_applied_requested_ref: None,
        scope_id: desired.scope_id.clone(),
        actions,
        drift_records,
        graph,
    })
}

/// Object ids of the desired snapshot's on-demand containers and native services
/// (unit-activation/On-demand unit recognition), resolved from the same
/// unit names, quadlet types and contents as the executable plan.
fn on_demand_objects(desired: &NormalizedSnapshot) -> BTreeSet<String> {
    let units = desired.objects.iter().filter_map(|object| {
        let fields = &object.material_fields;
        let quadlet_type: &'static QuadletType = match fields.get("quadlet_type")?.as_str() {
            "container" => &QuadletType::Container,
            "service" => &QuadletType::Service,
            "timer" => &QuadletType::Timer,
            "path" => &QuadletType::Path,
            _ => return None,
        };
        Some((
            fields.get("unit_name")?.as_str(),
            quadlet_type,
            fields.get("contents")?.as_str(),
        ))
    });
    let runtime_units = on_demand_units(units);
    desired
        .objects
        .iter()
        .filter(|object| {
            matches!(
                object.material_fields.get("quadlet_type").map(String::as_str),
                Some("container" | "service")
            ) && runtime_units.contains(&systemd_unit_for_quadlet_file(&object.object_id))
        })
        .map(|object| object.object_id.clone())
        .collect()
}

/// Reason prefix of a failed on-demand unit's `no_op` entry
/// (`on-demand unit's last run failed: exit-code`).
pub const ON_DEMAND_REASON_PREFIX: &str = "on-demand unit's ";

/// Plan reason of a failed on-demand unit, from its verification detail.
fn on_demand_failure_reason(details: &str) -> String {
    if details.starts_with(ON_DEMAND_FAILURE_PREFIX) {
        format!("{ON_DEMAND_REASON_PREFIX}{details}")
    } else {
        format!("{ON_DEMAND_REASON_PREFIX}verification failed: {details}")
    }
}

/// A socket never triggers a dependent's restart: the executable plan only
/// stops and starts the service a socket activates, reported on the socket's
/// own entry. The socket edge stays in the graph for ordering and blocking.
/// Sockets are recognized by quadlet type, not by name: a managed config
/// path may also end in `.socket`.
fn restart_trigger_dependency(
    dependency_context: &[String],
    changed_by_object: &BTreeMap<String, DeterministicActionClass>,
    desired_map: &BTreeMap<&str, &crate::core::types::NormalizedManagedObject>,
) -> Option<String> {
    let is_socket_unit = |dependency: &str| {
        desired_map
            .get(dependency)
            .and_then(|object| object.material_fields.get("quadlet_type"))
            .is_some_and(|quadlet_type| quadlet_type == "socket")
    };
    dependency_context
        .iter()
        .filter(|dependency| !is_socket_unit(dependency))
        .find_map(|dependency| {
            changed_by_object
                .get(dependency)
                .and_then(|classification| {
                    matches!(
                        classification,
                        DeterministicActionClass::Create
                            | DeterministicActionClass::Update
                            | DeterministicActionClass::Replace
                            | DeterministicActionClass::Restart
                    )
                    .then(|| dependency.clone())
                })
        })
}

pub fn plan_rollback_reconciliation(
    target_snapshot: &NormalizedSnapshot,
    current_applied: Option<&NormalizedSnapshot>,
    actual: &NormalizedSnapshot,
    target_revision_id: &str,
) -> Result<DeterministicReconciliationPlan, CoreError> {
    let mut plan = plan_deterministic_reconciliation(target_snapshot, current_applied, actual)?;
    for action in &mut plan.actions {
        action.reason = match action.classification {
            DeterministicActionClass::Delete | DeterministicActionClass::Replace => format!(
                "rollback to {} requires disruptive {}",
                target_revision_id,
                action_class_label(&action.classification)
            ),
            _ => format!("rollback to {}: {}", target_revision_id, action.reason),
        };
    }
    Ok(plan)
}

pub fn plan_mount_units(
    declaration: &MountDeclaration,
    dependencies: &[MountDependency],
) -> GeneratedUnitSet {
    let mount_unit_name = declaration.mount_unit_name();
    let automount_unit_name = declaration.automount_unit_name();
    let service_dependency_edits = dependencies
        .iter()
        .filter(|dependency| dependency.mount_ids.iter().any(|id| id == &declaration.id))
        .map(|dependency| ServiceDependencyEdit {
            service_name: dependency.service_name.clone(),
            requires_mounts_for: dependency.consumed_paths.clone(),
            after_units: explicit_dependency_units(declaration),
            requires_units: explicit_dependency_units(declaration),
        })
        .collect();

    let mut removal_candidates = vec![mount_unit_name.clone()];
    if let Some(unit) = &automount_unit_name {
        removal_candidates.insert(0, unit.clone());
    }

    GeneratedUnitSet {
        declaration_id: declaration.id.clone(),
        mount_unit_name,
        automount_unit_name,
        service_dependency_edits,
        removal_candidates,
    }
}

fn index_normalized_objects(
    objects: &[crate::core::types::NormalizedManagedObject],
) -> BTreeMap<&str, &crate::core::types::NormalizedManagedObject> {
    let mut map = BTreeMap::new();
    for object in objects {
        map.insert(object.object_id.as_str(), object);
    }
    map
}

fn ordered_desired_ids(graph: &SemanticDependencyGraph) -> Vec<String> {
    let mut incoming = BTreeMap::<&str, usize>::new();
    let mut outgoing = BTreeMap::<&str, Vec<&str>>::new();
    for node in &graph.nodes {
        incoming.insert(node.object_id.as_str(), 0);
        outgoing.insert(node.object_id.as_str(), Vec::new());
    }
    for edge in &graph.edges {
        if incoming.contains_key(edge.to_object_id.as_str())
            && outgoing.contains_key(edge.from_object_id.as_str())
        {
            *incoming
                .get_mut(edge.to_object_id.as_str())
                .expect("incoming edge") += 1;
            outgoing
                .get_mut(edge.from_object_id.as_str())
                .expect("outgoing edge")
                .push(edge.to_object_id.as_str());
        }
    }

    let mut ready = BTreeSet::new();
    for node in &graph.nodes {
        if incoming.get(node.object_id.as_str()) == Some(&0) {
            ready.insert(node.ordering_key.clone());
        }
    }

    let mut ordered = Vec::new();
    while let Some(next) = ready.pop_first() {
        ordered.push(next.clone());
        let neighbors = outgoing.get(next.as_str()).cloned().unwrap_or_default();
        for neighbor in neighbors {
            let count = incoming.get_mut(neighbor).expect("neighbor present");
            *count -= 1;
            if *count == 0 {
                ready.insert(neighbor.to_string());
            }
        }
    }

    ordered
}

fn action_reason(
    desired: &crate::core::types::NormalizedManagedObject,
    applied: Option<&&crate::core::types::NormalizedManagedObject>,
    actual: Option<&&crate::core::types::NormalizedManagedObject>,
    dependency_context: &[String],
    runtime_variance: Option<&str>,
) -> String {
    if dependency_context
        .iter()
        .any(|dependency| dependency == &desired.object_id)
    {
        "object declares a self-dependency".to_string()
    } else if let Some(details) = runtime_variance {
        format!("runtime reconciliation required: {details}")
    } else if dependency_context.is_empty() {
        action_reason_without_dependencies(desired, applied, actual)
    } else if actual.is_none() {
        "object missing from actual state after dependency prerequisites".to_string()
    } else if actual != Some(&desired) {
        "actual state diverged from desired snapshot after dependency ordering".to_string()
    } else if applied != Some(&desired) {
        "desired snapshot changed since last applied state but actual already converged".to_string()
    } else {
        "desired, last applied, and actual state already match after dependency ordering"
            .to_string()
    }
}

fn action_reason_without_dependencies(
    desired: &crate::core::types::NormalizedManagedObject,
    applied: Option<&&crate::core::types::NormalizedManagedObject>,
    actual: Option<&&crate::core::types::NormalizedManagedObject>,
) -> String {
    if actual.is_none() {
        "object missing from actual state".to_string()
    } else if actual != Some(&desired) {
        "actual state diverged from desired snapshot".to_string()
    } else if applied != Some(&desired) {
        "desired snapshot changed since last applied state but actual already converged".to_string()
    } else {
        "desired, last applied, and actual state already match".to_string()
    }
}

fn semantic_diff(
    desired: &crate::core::types::NormalizedManagedObject,
    actual: Option<&&crate::core::types::NormalizedManagedObject>,
    applied: Option<&&crate::core::types::NormalizedManagedObject>,
) -> BTreeMap<String, String> {
    if actual == Some(&desired) {
        return BTreeMap::new();
    }
    let mut diff = BTreeMap::new();
    for (key, desired_value) in &desired.material_fields {
        let actual_value = actual.and_then(|object| object.material_fields.get(key));
        let applied_value = applied.and_then(|object| object.material_fields.get(key));
        if actual_value != Some(desired_value) || applied_value != Some(desired_value) {
            diff.insert(
                key.clone(),
                format!(
                    "desired={} actual={} applied={}",
                    desired_value,
                    actual_value.map(String::as_str).unwrap_or("<absent>"),
                    applied_value.map(String::as_str).unwrap_or("<absent>"),
                ),
            );
        }
    }
    diff
}

pub fn ordered_delete_ids(
    actual: &NormalizedSnapshot,
    desired: &NormalizedSnapshot,
) -> Result<Vec<String>, ValidationError> {
    let actual_graph = build_semantic_dependency_graph(actual);
    let graph_edges = actual_graph
        .edges
        .iter()
        .map(|edge| (edge.from_object_id.clone(), edge.to_object_id.clone()))
        .collect::<Vec<_>>();
    detect_semantic_dependency_cycle(&graph_edges)?;

    let desired_ids = desired
        .objects
        .iter()
        .map(|object| object.object_id.as_str())
        .collect::<HashSet<_>>();
    let mut stale = ordered_desired_ids(&actual_graph)
        .into_iter()
        .filter(|object_id| !desired_ids.contains(object_id.as_str()))
        .collect::<Vec<_>>();
    stale.reverse();
    Ok(stale)
}

fn explicit_dependency_units(declaration: &MountDeclaration) -> Vec<String> {
    match declaration.automount_unit_name() {
        Some(automount_unit) => vec![automount_unit, declaration.mount_unit_name()],
        None => vec![declaration.mount_unit_name()],
    }
}

/// unit-activation/Native unit enable and disable lifecycle: `reenable` a
/// created or changed installable unit, `disable` a changed unit that was
/// installable and no longer is, and `disable` every removed native unit
/// (a no-op without links). Templates are never installable, so they never
/// get either step.
fn enablement_action(diff: &DiffItem) -> Option<PlanActionType> {
    let installable = |workload: &Option<Workload>| {
        workload.as_ref().is_some_and(|workload| {
            is_installable_unit(
                &workload.systemd_unit_name,
                &workload.quadlet_type,
                &workload.quadlet_contents,
            )
        })
    };
    match diff.kind {
        DiffKind::Add | DiffKind::Change if installable(&diff.desired) => {
            Some(PlanActionType::EnableUnit)
        }
        DiffKind::Change if installable(&diff.observed) => Some(PlanActionType::DisableUnit),
        DiffKind::Remove
            if diff.observed.as_ref().is_some_and(|workload| {
                is_native_unit_type(&workload.quadlet_type)
                    && !is_template_unit_file(&workload.systemd_unit_name)
            }) =>
        {
            Some(PlanActionType::DisableUnit)
        }
        _ => None,
    }
}

fn actions_for_diff(
    diff: &DiffItem,
    prepared_path: Option<&str>,
    socket_stems: &HashSet<String>,
    service_stems: &HashSet<String>,
    automount_stems: &HashSet<String>,
) -> Vec<PlanAction> {
    let name = diff.name.as_str();
    let quadlet_type = diff
        .desired
        .as_ref()
        .or(diff.observed.as_ref())
        .map(|workload| workload.quadlet_type.clone());
    // The enable or disable step runs after the reload of a written unit, and
    // between the stop and the file removal of a removed one.
    let enablement = enablement_action(diff);
    let manage_unit = match quadlet_type {
        // Templates are written and reloaded, never activated themselves.
        _ if is_template_unit_file(name) => false,
        Some(QuadletType::SocketDropIn) => false,
        Some(QuadletType::ConfigFile) => false,
        Some(QuadletType::Volume) => false,
        Some(QuadletType::Mount | QuadletType::Automount) => true,
        Some(ref service) if is_service_like(service) => {
            let stem = stem_for_unit_name(name);
            match stem {
                Some(stem) => !socket_stems.contains(stem),
                None => true,
            }
        }
        _ => true,
    };
    let reload_systemd = !matches!(quadlet_type, Some(QuadletType::ConfigFile));
    let skip_mount_activation = matches!(quadlet_type, Some(QuadletType::Mount))
        && stem_for_unit_name(name)
            .map(|stem| automount_stems.contains(stem))
            .unwrap_or(false);
    match diff.kind {
        DiffKind::Add => {
            let mut actions = Vec::new();
            if matches!(quadlet_type, Some(QuadletType::Mount)) {
                if let Some(path) = prepared_path {
                    actions.push(action(PlanActionType::PreparePath, path));
                }
            }
            actions.push(action(PlanActionType::WriteQuadlet, name));
            if reload_systemd {
                actions.push(action(PlanActionType::ReloadSystemd, name));
            }
            if let Some(enablement) = enablement.clone() {
                actions.push(action(enablement, name));
            }
            if manage_unit && !skip_mount_activation {
                actions.push(action(PlanActionType::StartUnit, name));
            }
            if should_restart_socket_for_dropin(quadlet_type.as_ref(), name) {
                if let Some(socket_unit) = socket_unit_from_dropin_name(name) {
                    actions.push(action(PlanActionType::RestartUnit, &socket_unit));
                }
            }
            if should_start_service_for_socket(quadlet_type.as_ref(), name, service_stems) {
                actions.push(action(
                    PlanActionType::StartUnit,
                    &format!("{}.service", stem_for_unit_name(name).unwrap_or(name)),
                ));
            }
            actions
        }
        DiffKind::Remove => {
            let mut actions = Vec::new();
            if manage_unit {
                actions.push(action(PlanActionType::StopUnit, name));
            }
            if let Some(enablement) = enablement.clone() {
                actions.push(action(enablement, name));
            }
            actions.push(action(PlanActionType::RemoveQuadlet, name));
            if reload_systemd {
                actions.push(action(PlanActionType::ReloadSystemd, name));
            }
            if should_restart_socket_for_dropin(quadlet_type.as_ref(), name) {
                if let Some(socket_unit) = socket_unit_from_dropin_name(name) {
                    actions.push(action(PlanActionType::RestartUnit, &socket_unit));
                }
            }
            actions
        }
        DiffKind::Change => {
            let mut actions = Vec::new();
            if matches!(quadlet_type, Some(QuadletType::Mount)) {
                if let Some(path) = prepared_path {
                    actions.push(action(PlanActionType::PreparePath, path));
                }
            }
            actions.push(action(PlanActionType::WriteQuadlet, name));
            if reload_systemd {
                actions.push(action(PlanActionType::ReloadSystemd, name));
            }
            if let Some(enablement) = enablement {
                actions.push(action(enablement, name));
            }
            if manage_unit && !skip_mount_activation {
                actions.push(action(PlanActionType::RestartUnit, name));
            }
            if should_restart_socket_for_dropin(quadlet_type.as_ref(), name) {
                if let Some(socket_unit) = socket_unit_from_dropin_name(name) {
                    actions.push(action(PlanActionType::RestartUnit, &socket_unit));
                }
            }
            if should_restart_service_for_container(quadlet_type.as_ref(), name, socket_stems) {
                actions.push(action(
                    PlanActionType::RestartUnit,
                    &format!("{}.service", stem_for_unit_name(name).unwrap_or(name)),
                ));
            }
            actions
        }
    }
}

fn action_class_label(action: &DeterministicActionClass) -> &'static str {
    match action {
        DeterministicActionClass::Create => "create",
        DeterministicActionClass::Update => "update",
        DeterministicActionClass::Delete => "delete",
        DeterministicActionClass::Replace => "replace",
        DeterministicActionClass::Recover => "recover",
        DeterministicActionClass::Restart => "restart",
        DeterministicActionClass::NoOp => "no_op",
        DeterministicActionClass::Blocked => "blocked",
    }
}

fn desired_socket_stems(workloads: &[crate::core::types::Workload]) -> HashSet<String> {
    workloads
        .iter()
        .filter(|workload| workload.quadlet_type == QuadletType::Socket)
        .filter_map(|workload| {
            stem_for_unit_name(&workload.systemd_unit_name).map(|s| s.to_string())
        })
        .collect()
}

/// Stems of desired containers and native services, whose `<stem>.service` a
/// same-stem socket activates.
fn desired_service_stems(workloads: &[crate::core::types::Workload]) -> HashSet<String> {
    workloads
        .iter()
        .filter(|workload| is_service_like(&workload.quadlet_type))
        .filter_map(|workload| {
            stem_for_unit_name(&workload.systemd_unit_name).map(|s| s.to_string())
        })
        .collect()
}

fn desired_automount_stems(workloads: &[crate::core::types::Workload]) -> HashSet<String> {
    workloads
        .iter()
        .filter(|workload| workload.quadlet_type == QuadletType::Automount)
        .filter_map(|workload| {
            stem_for_unit_name(&workload.systemd_unit_name).map(|s| s.to_string())
        })
        .collect()
}

fn stem_for_unit_name(name: &str) -> Option<&str> {
    Path::new(name).file_stem().and_then(|stem| stem.to_str())
}

fn should_start_service_for_socket(
    quadlet_type: Option<&QuadletType>,
    name: &str,
    service_stems: &HashSet<String>,
) -> bool {
    if !matches!(quadlet_type, Some(QuadletType::Socket)) {
        return false;
    }
    match stem_for_unit_name(name) {
        Some(stem) => service_stems.contains(stem),
        None => false,
    }
}

fn should_restart_service_for_container(
    quadlet_type: Option<&QuadletType>,
    name: &str,
    socket_stems: &HashSet<String>,
) -> bool {
    if !quadlet_type.is_some_and(is_service_like) {
        return false;
    }
    match stem_for_unit_name(name) {
        Some(stem) => socket_stems.contains(stem),
        None => false,
    }
}

fn should_restart_socket_for_dropin(quadlet_type: Option<&QuadletType>, name: &str) -> bool {
    matches!(quadlet_type, Some(QuadletType::SocketDropIn))
        && socket_unit_from_dropin_name(name).is_some()
}

fn socket_unit_from_dropin_name(name: &str) -> Option<String> {
    let marker = ".socket.d/";
    name.find(marker)
        .map(|idx| name[..idx + ".socket".len()].to_string())
}

fn order_diffs(diffs: &mut [DiffItem]) {
    diffs.sort_by(|a, b| {
        let a_key = ordering_key(a);
        let b_key = ordering_key(b);
        a_key.cmp(&b_key)
    });
}

fn ordering_key(diff: &DiffItem) -> (u8, String) {
    let quadlet_type = diff
        .desired
        .as_ref()
        .or(diff.observed.as_ref())
        .map(|w| w.quadlet_type.clone());

    let order = match diff.kind {
        DiffKind::Remove => reverse_order_for_type(quadlet_type),
        _ => order_for_type(quadlet_type),
    };

    (order, diff.name.clone())
}

fn order_for_type(quadlet_type: Option<QuadletType>) -> u8 {
    match quadlet_type {
        Some(QuadletType::ConfigFile) => 0,
        Some(QuadletType::Mount) => 1,
        Some(QuadletType::Automount) => 2,
        Some(QuadletType::Volume) => 3,
        Some(QuadletType::Network) => 4,
        // Targets (synchronization points) and Paths (watchers)
        // settle ahead of the active workloads that depend on them.
        Some(QuadletType::Target) => 5,
        Some(QuadletType::Path) => 6,
        Some(QuadletType::Container) => 7,
        // Native services follow containers, ahead of the sockets and
        // timers that name them.
        Some(QuadletType::Service) => 8,
        Some(QuadletType::SocketDropIn) => 9,
        Some(QuadletType::Socket) => 10,
        // Timer activations come after their backing service exists.
        Some(QuadletType::Timer) => 11,
        Some(QuadletType::Pod) => 12,
        None => 13,
    }
}

fn reverse_order_for_type(quadlet_type: Option<QuadletType>) -> u8 {
    match quadlet_type {
        // Removal is the inverse: tear down activators first, then
        // workloads, then synchronization points, then storage.
        Some(QuadletType::Timer) => 0,
        Some(QuadletType::SocketDropIn) => 1,
        Some(QuadletType::Socket) => 2,
        Some(QuadletType::Path) => 3,
        Some(QuadletType::Service) => 4,
        Some(QuadletType::Container) => 5,
        Some(QuadletType::Target) => 6,
        Some(QuadletType::Network) => 7,
        Some(QuadletType::Volume) => 8,
        Some(QuadletType::Automount) => 9,
        Some(QuadletType::Mount) => 10,
        Some(QuadletType::ConfigFile) => 11,
        Some(QuadletType::Pod) => 12,
        None => 13,
    }
}

fn action(action_type: PlanActionType, name: &str) -> PlanAction {
    PlanAction {
        action_type,
        target: name.to_string(),
        preconditions: Vec::new(),
        postconditions: Vec::new(),
    }
}

fn map_validation_error(err: ValidationError) -> CoreError {
    CoreError::new(FailureClass::Validation, err.message)
}

/// Returns true when a normalized workload object's raw quadlet contents directly
/// reference `config_path` as an EnvironmentFile or Volume source.
///
/// Used as a fallback dependency check when no applied snapshot is available
/// (first reconcile / after state reset), because in that case the workload's
/// `dependency_refs` were derived from the current desired state which no longer
/// lists the removed path in `managed_config_paths`.
fn normalized_object_references_config(
    obj: &crate::core::types::NormalizedManagedObject,
    config_path: &str,
) -> bool {
    let Some(contents) = obj.material_fields.get("contents") else {
        return false;
    };
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if let Some(value) = line.strip_prefix("EnvironmentFile=") {
            // Optional-file marker ('-') is stripped before comparison.
            if value.trim_start_matches('-').trim() == config_path {
                return true;
            }
        } else if let Some(value) = line.strip_prefix("Volume=") {
            if let Some(source) = value.split(':').next().map(str::trim) {
                if source == config_path
                    || config_path.starts_with(&format!("{source}/"))
                {
                    return true;
                }
            }
        }
    }
    false
}
