# Design

## Context

See proposal.md (Why) for the field failure. The current code has these properties:

- **Two planners.** `core::planner::plan` turns `diff_workloads` into the executable `PlanAction` list that `io::apply` runs. `actions_for_diff` emits `StartUnit`/`RestartUnit`/`StopUnit` for every kind except volumes, socket drop-ins, config files and socket-activated containers. The socket rules add `<stem>.service` starts and restarts, and the config pass adds `RestartUnit`s. `plan_deterministic_reconciliation_with_runtime` builds the per-object entries that `plan`, `apply` and `explain` render. Objects are keyed by file name, so the template's object id is `site-build@.container`.
- **Observation queries every unit.** `io::observed::read_systemd_units` runs `systemctl show <unit> --property=ActiveState,UnitFileState` for every non-config, non-drop-in workload found on disk. Any stderr other than "not found" becomes `ObservedError::SystemdQueryFailed`, and `plan` fails. For `site-build@.service` systemd answers "neither a valid invocation ID nor unit name", so a template on disk breaks every command that observes, whether or not it is still desired.
- **Verification and recovery.** `core::verify::verify_state` verifies every desired workload except config files and socket drop-ins. `core::reconcile::augment_plan_with_recovery_actions` adds a `StartUnit` for every failed target. A template would fail with `unit not found`, so recovery would start it.
- **Apply.** `io::apply::unit_name_for_start_stop` already passes through any target whose extension is `.service`, `.socket`, `.timer`, `.target`, `.path`, `.mount` or `.automount`, so instance unit names resolve without new code. `remaining_step_counts` and `ApplyObjectEvent` are keyed by action target, and `ApplyProgressRenderer` only knows plan entry names.
- **Loading.** `io::repo` and `io::quadlet::parse_quadlet_name` accept `@` in file names today, with no restriction.
- **Naming.** `core::unit::systemd_unit_for_quadlet_file` appends `-volume`/`-network`/`-pod` to the stem, so `cache@.volume` becomes `cache@-volume.service`, an instance name of a different template (`cache@.service`).
- **Uniqueness.** `validate_workloads` (`core::validation`, run by `plan()`) rejects duplicate *file* names only. Two artifacts with the same runtime unit, such as `data.volume` and `data-volume.container`, pass today, and Quadlet then generates two `data-volume.service` units.
- **Podman behavior** (Quadlet 5.8.7, `quadlet -dryrun`): `<p>@.volume` generates `<p>-volume@.service` and creates the volume `systemd-<p>-%i` (`VolumeName=` with `%i` is honored); `<p>@.network` likewise generates `<p>-network@.service`. A container cannot reference a template volume or network by file name (`Volume=cache@%i.volume` fails with "requested Quadlet source … not found"), so it is wired by hand: `Requires=`/`After=cache-volume@%i.service` plus `Volume=systemd-cache-%i:/c`. Instance files (`cache@main.volume`, `net@lan.network`) generate broken units (`net@lan-network.service`, network `systemd-net@la-%i`). `grp@.pod` generates a pod named `systemd-grp@` without the instance. systemd allows templates only for service, socket, target, timer and path units.

## Goals / Non-Goals

**Goals:**
- Recognize templates in one place and use that predicate in observation, planning, verification, recovery and rendering.
- Make instance handling explicit plan data: dispositions in the plan model, actions in the executable plan.

**Non-Goals:**
- On-demand activation, `Result=` health, enable/disable of `[Install]` units, native `.service` support (later `unit-activation` changes).
- Dependency inference for template volumes and networks. Quadlet cannot reference them by file name, so containers declare `Requires=<p>-volume@%i.service`, which names no desired workload and adds no edge.
- `systemctl reset-failed` for failed instances left behind after removal. It is not in the supported mutation set.
- Changing the socket-specific requirements owned by `socket-restart-sequence`.

## Decisions

### D1: One pure predicate on the file name
`core::unit::is_template_unit_file(name)` returns true when the file name, minus its final extension, ends in `@`. It returns false for config paths (`/…`) and for socket drop-ins (`….socket.d/…`). `systemd_unit_for_quadlet_file` inserts the kind suffix before the `@` for templates (`cache@.volume` → `cache-volume@.service`, `lan@.network` → `lan-network@.service`); non-template names are unchanged. A companion `template_instance_pattern(name)` maps `site-build@.container` → `site-build@*.service`, `lan@.network` → `lan-network@*.service` and `backup@.timer` → `backup@*.timer`. It reuses `systemd_unit_for_quadlet_file` and inserts `*` after the `@`.
- *Alternative: a `QuadletType::Template` variant.* Rejected. Being a template is orthogonal to kind: a template container is still a container for placement, drop-in merging, identity (`container/…`) and ordering. A new variant would double every `match` on kind.
- *Alternative: a flag on `Workload` set by the loader.* Rejected. Observed workloads come from disk too, and both sides must agree. A predicate derived from the name cannot drift.

### D2: Activation guard as the planner's last pass
`actions_for_diff` treats templates like volumes (`manage_unit = false`). Then a final pass in `plan()` drops every `StartUnit`, `RestartUnit` or `StopUnit` whose target resolves to a template unit. The target resolves through `systemd_unit_for_quadlet_file` plus `is_template_unit_file` on the result. The pass runs after the socket rules and the config-restart pass. `augment_plan_with_recovery_actions` filters templates through `workload_supports_runtime_recovery` too.
- *Alternative: only change `actions_for_diff`.* Rejected. The socket rules and the config pass build targets from stems (`<stem>.service`), and so will `socket-restart-sequence`. A shared final pass catches all of them, including rules added later.
- *Alternative: filter in `io::apply`.* Rejected. The plan would still list actions that never run. Planning belongs in the functional core.

### D3: Observation never queries templates and lists instances by pattern
`read_systemd_units` skips template workloads. A new `read_template_instances` in `io::observed` runs once per observed template workload except volume templates, gated on the existing `systemctl_available()`:
`systemctl list-units --full --plain --no-legend --no-pager --state=active,activating,reloading <pattern>`
The command is called without a shell. It parses the UNIT and ACTIVE columns, keeps only names that start with the template's prefix plus `@`, have a non-empty instance part and end with its suffix, and stores the sorted result in a new `ObservedState.template_instances: BTreeMap<String, Vec<String>>` keyed by template file name. If the command exits non-zero, the function logs `log::warn!("template instance discovery failed for <template>: <stderr>")` and stores no entry.
- *Alternative: one `list-units '*@*'` call partitioned in the core.* This is viable and uses fewer subprocesses. It was rejected for now because hosts carry few templates, and per-template calls keep the failure and its warning scoped to one template.
- *Alternative: derive instances from the template (`systemctl show site-build@.service`).* Rejected. That is the query that fails today.
- Volume templates are skipped because quadlet-artifacts/Volume lifecycle never stops or restarts a volume unit. Restarting `cache-volume@main.service` would only re-run `podman volume create --ignore`, which leaves an existing volume unchanged, and stopping it deletes nothing.

### D4: "Running" means active, activating or reloading
- *Alternative: SUB state `running`.* Rejected. The motivating builds are oneshot units, which stay `activating` for the whole run.
- *Alternative: everything not inactive, including `failed`.* Rejected. Stopping or restarting failed instances is a recovery action nobody requested.

A listed unit counts only if systemd loaded it from the template: one `systemctl show --property=Id,FragmentPath` per template with listed units keeps those whose fragment is the template unit (`site-build@.service`, `backup@.timer`). A failed query is handled like a failed listing.
- *Alternative: compare against the observed workload files.* Rejected. Native units outside core-ops are not observed, so an independent `backup@daily.timer` would be taken for an instance of a managed `backup@.timer`.

### D5: Templates leave verification, recovery and restart classification
`verify_state` filters templates out, so no `VerificationResult` exists for them. They therefore never appear in convergence targets, are never classified `recover`, and explain never reports them `failed`. The deterministic planner skips templates in both dependency-driven restart rules, using the same predicate on `object_id`, so a template whose config prerequisite changes stays `no_op`; its running instances are reported through D6/D7 instead. The executable config pass never restarts a template anyway, because its runtime unit is never in `observed.units`.
- *Alternative: let the template be classified `restart` with no executable action.* Rejected. Apply would report `restarted` for something it never touched, which is a template-specific instance of baseline finding reconciliation D22.

### D6: Instance actions are ordinary stop/restart actions in the executable plan
A pure helper `template_instance_dispositions(desired, observed, restart_instances) -> BTreeMap<template, Vec<(unit, disposition)>>` computes `keeps_old_definition` / `restart` for changed templates and for desired templates that reference an added, changed or removed managed config file, and `stop` for removed ones. Config references are found with the same matcher the executable config pass uses (`EnvironmentFile=` path, `Volume=` source equal to the path or a parent). A template both changed and config-affected yields one disposition per instance. Running instances come from `observed.template_instances`. `plan()` gains a `restart_template_instances: bool` input and uses the helper:
- removed template: one `StopUnit <instance>` per `stop` before `RemoveQuadlet`, inside the diff's contiguous block;
- changed or config-affected template with the flag: one `RestartUnit <instance>` per `restart` after `ReloadSystemd` and the config writes. Apply defers restarts until all writes and reloads are done anyway.

Apply runs an instance restart as `systemctl restart --no-block <instance>`, recognised by the precondition below. A blocking restart of a `Type=oneshot` instance waits for the whole build, with no start timeout by default. Stops stay blocking, so an instance is down before its template file is removed.

Each instance action carries the precondition `template instance of <template file>`. The target is the instance unit name, which `unit_name_for_start_stop` and pre-flight validation already accept. The D2 guard does not touch these actions, because an instance is not a template.
- *Alternative: blocking instance restarts.* Rejected. `apply` and the agent would hang for the length of a run-once build.
- *Alternative: a new `RestartInstance` action type.* Rejected. reconciliation/Supported mutation actions fixes the set, and start/restart/stop already cover this.
- *Alternative: discover and act on instances inside `io::apply`.* Rejected. The plan would hide host mutations, against principles 2 and 7.

### D7: The plan model carries dispositions on the template's entry
`DeterministicPlannedAction` gains `template_instances: Vec<TemplateInstanceNote { unit, disposition }>`. After the deterministic plan is built, `cli::plan` and `cli::apply` call `annotate_template_instances(plan, &dispositions)` with the same helper output as D6, so the executable plan and the rendered plan cannot disagree. The annotation attaches to `update` and `delete` entries, and to a template's `no_op` entry when a config file it references changed. Such an entry stays `no_op` (D5), shows its instance lines under `[·] Unchanged`, and stays hidden in live apply output unless an instance action fails. `cli::report` serializes it as the entry field `instances` (omitted when empty) and renders the human instance lines (operator-output/Plan instance lines) between the entry line and the diff evidence.
- *Alternative: instance entries as managed objects with action `restart`.* Rejected. It violates unit-activation/Template instances are not managed objects, inflates counts, and would need identities and explain support for things core-ops does not own.
- *Alternative: a top-level `notices` array.* Rejected. operator-output/Plan JSON document forbids extra top-level fields, and the notice belongs next to the template that causes it.

### D8: Apply attributes instance actions to the template's entry
`apply_plan_with_desired_and_events` maps an action that has the `template instance of <t>` precondition to target `<t>` in `remaining_step_counts` and in every `ApplyObjectEvent`. The template's entry therefore completes after its instance actions, and a failure surfaces as `Failed { target: <t>, error: "<systemctl error> (instance <unit>)" }`. The CLI apply and agent paths log one `info` line per `keeps_old_definition` disposition.
- *Alternative: separate live lines per instance.* Rejected. They would need plan entries (see D7).

### D9: Flag plumbing
- `PlanArgs` and `ApplyArgs` gain `--restart-instances` (bool, default false, help text warns that running instances are interrupted). It combines freely with `--json`, `--source-repo` and rollback flags. Rollback execution and `--rollback-plan-only` use the same apply and plan paths and honor it.
- `ReconcileDependencies` gains a plain `restart_template_instances: bool` field, read by `reconcile_apply` and the plan paths. Every construction site in `src/main.rs`, `src/cli/{plan,apply,explain,agent}.rs` and tests sets it. `explain` always passes `false`, so it shows the default dispositions.
- `AgentArgs` gains `--restart-instances`. `main.rs` resolves it next to the other `CORE_OPS_*` fallbacks: the flag wins, else `CORE_OPS_RESTART_INSTANCES` is parsed as `1|true` → on and unset/empty/`0|false` → off. Any other value is an error before `run_agent` reads the status snapshot. `AgentConfig` gains `restart_template_instances`.
- *Agent alternative: no flag.* Rejected. Unattended hosts would never roll template changes into long-lived instances without manual work. *Alternative: on by default for the agent.* Rejected as a disruptive default (principle 8). *Alternative: flag only, no variable.* Rejected. The shipped `core-ops.service` has a fixed `ExecStart`, and every other agent option can be set from a drop-in through `Environment=`.

### D10: Template kinds follow Podman's and systemd's own naming
`io::repo` accepts template stems on `.container`, `.volume`, `.network`, `.socket`, `.timer`, `.path` and `.target`, and rejects `.pod`, `.mount` and `.automount` with `template unit not supported: <path>` (source-layout/Template stems by unit kind). It also rejects `.volume`, `.network` and `.pod` files with text after an `@` with `template instance file not supported: <path>` (source-layout/Quadlet instance files are limited to containers). Volume and network templates use Quadlet's names (D1), verified against Podman 5.8.7.
- Pods are rejected because Quadlet gives every instance the same pod name. Mounts and automounts are rejected because systemd does not template them.
- Instance files are rejected because Quadlet generates a unit that systemd parses as an instance of another template. Container instance files are a documented Quadlet feature and stay ordinary units.
- These rejections only affect inputs that never produced a working unit, so they are not a breaking change (`minor`, not `major`).
- *Alternative: reject volume and network templates too.* Rejected. Podman defines their names, and the naming fix costs about the same as the rejection.

### D11: Coordination with `socket-restart-sequence`
This change modifies no socket-specific requirement. The D2 guard drops any socket-originated action that targets a template (for example `app@.socket` with `app@.container`, or a drop-in under `app@.socket.d/`). The other change must emit its stop/restart/start sequence as normal plan actions so the guard applies. Whichever change merges second rebases its planner edits onto the other's.

### D12: Baseline defect candidates in the touched code (`docs/follow-ups.md`, Capability Baseline Findings). None are folded in.
- *Plan classifies a restart for a stopped consumer, but apply executes none* (reconciliation D22) and *inactive socket-activated consumer reports `restarted`* (operator-output D17). These touch the same restart-classification code. D5 keeps templates out of the problem, but the general fix changes classification for all units and deserves its own change.
- *Explain reports `failed` for containers that do not exist yet* (operator-output D10). Templates avoid it because they are never verified. The general fix is unrelated.
- *Suggested checks name a nonexistent `<stem>.service`* (operator-output D22). A template's failure block would suggest `systemctl status site-build@.service`. This is cosmetic and is left for the D22 fix.
- *A hard error after the in-progress write leaves `status.json` at `in_progress`* (controller-state decision 22). A failing instance stop or restart is such a hard error and behaves the same way.
- *A socket drop-in removed from desired state is never observed or removed.* It touches `io::observed` but not templates.

### D13: Runtime unit names must be unique
`validate_workloads` gains a second set keyed by `systemd_unit_for_quadlet_file(file_name)` for unit workloads, failing with `runtime unit conflict: <unit> (<a>, <b>)` (names sorted) under the existing `DuplicateUnitName` kind and exit status (source-layout/Runtime unit names are unique across selected services). It catches `cache@.volume` with `cache-volume@.container`, and the same pre-existing collision between non-template artifacts such as `data.volume` and `data-volume.container`. Those never worked, since Quadlet generates two units with one name, so failing them is not a breaking change.

## Risks / Trade-offs

- [Instances start or stop between `plan` and `apply`] → apply re-discovers during its own observation, and the plan is documented as a snapshot.
- [Glob metacharacters or `\` escapes in unit names make the pattern match too much] → results are re-filtered by exact prefix and suffix after listing.
- [Discovery fails during a removal, so a running instance outlives its deleted unit file] → a warning names the template. The next run no longer sees the template, so the operator has to stop the instance manually. This is the accepted cost of "a template never makes plan fail".
- [Failed instances linger as `not-found failed` after removal] → documented. `reset-failed` is outside the supported mutation set.
- [`--restart-instances` interrupts an in-progress oneshot build] → it is opt-in and its help text says so.
- [`apply --no-reload --restart-instances` restarts instances with the old definition] → documented as the operator's combination. No special case.
- [Podman naming differs on the field host] → volume/network template names were verified with Quadlet 5.8.7 only; the reporting host runs Podman 6.1.3. The VM scenario runs against the blessed profile's Podman and fails visibly if the names differ.
- [Restarting a network template's instances does not apply changed network options] → `podman network create --ignore` keeps an existing network, as for non-template networks today. Documented.

## Migration Plan

No data migration. A host broken by the old behavior (template on disk, every plan failing) plans and applies normally after the upgrade. A still-desired template becomes `no_op` or `update`, and a no-longer-desired one becomes a delete that stops running instances. Downgrading to an older core-ops brings the failure back while a template is on disk.

## Open Questions

None. Podman naming for templates is settled by D10. Config changes reach template instances (D6).

## Constitution Check

- **1 Functional core, imperative shell**: detection, the guard, dispositions and annotation are pure. Instance discovery and `systemctl` calls stay in `io::observed` and `io::apply`.
- **2 Declarative state**: running instances are observed data, and dispositions and instance actions are plan data.
- **3 Simplicity**: one predicate and one helper. No new artifact kind and no new action type.
- **4 Explicit effects and failure**: instance stops and restarts appear in the plan. **Exemption**: an instance discovery failure is logged and treated as "no instances" rather than failing the run. This is required by the decided rule that a template never makes `plan` fail, and the warning names the template.
- **5 Idempotence**: a re-apply after a template change plans no instance actions, because the template is no longer changed.
- **6 Native interfaces**: systemd template semantics and `systemctl list-units` patterns, no custom tracking.
- **7 Observability**: plan JSON `instances`, human instance lines, apply attribution, and info logs for kept definitions.
- **8 Safe defaults**: instance restarts are opt-in on every command, and the agent is off unless configured.
- **9 Conservative evolution**: the new flag, environment variable and JSON field are additive. The new load and validation errors affect only inputs that could not deploy before (D10, D13).
- **10 Tests define the contract**: unit and integration tests, plus the accepted VM scenario `accepted-template-quadlet-lifecycle`.
- **13 Release intent**: `minor`.
