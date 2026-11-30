# Design

## Context

See proposal.md (Why). Current state:

- **Executable plan** (`src/core/planner.rs`):
  - `actions_for_diff` gives a created container `StartUnit` and a changed one `RestartUnit`. A created socket also starts its same-stem service.
  - The socket service pass (socket-restart-sequence) starts or restarts the services of created and changed sockets. Its start of a service the plan stopped carries the precondition `activated service for <socket>` (`SOCKET_SERVICE_PRECONDITION`).
  - The config-restart pass restarts active consumers of changed config files.
  - The template activation guard (`is_template_activation`) then drops every start, stop and restart of a template unit, whichever rule produced it.
- **Runtime recovery** (`src/core/reconcile.rs`, `augment_plan_with_recovery_actions`): `apply` adds `StartUnit` for every desired workload whose verification failed, filtered by `workload_supports_runtime_recovery`.
- **Verification** (`src/core/verify.rs`, `verify_workload`): a unit passes only when `active`. The exception is a socket-activated service, which also passes when `inactive` while one of its sockets is active.
- **Observation** (`src/io/observed.rs`, `query_unit_state`): it queries `ActiveState,UnitFileState`. `activating` and `reloading` map to `Inactive`. A unit that systemd has not loaded (`systemctl show` still exits 0 with `LoadState=not-found`) also looks `Inactive`.
- **Deterministic plan** (`plan_deterministic_reconciliation_with_runtime`): a failed verification becomes `recover`, and two passes reclassify `no_op` consumers as `restart`. Templates are exempt from both passes. The CLI builds the desired snapshot with `build_desired_snapshot_from_state`, which keeps each unit's `contents` and `quadlet_type`.
- **`[X-CoreOps]`** is validated only for mounts and automounts (`validate_x_coreops_keys`). In quadlets it is not validated, and Podman's generator copies the section into the generated service, where systemd ignores `X-` sections.
- **Timers and paths** load as native units (`QuadletType::Timer`, `QuadletType::Path`). core-ops never reads their `Unit=`.

## Goals / Non-Goals

**Goals:**
- One resolver decides what is on-demand. The executable plan, the deterministic plan, recovery and verification all use it, so plan, apply and verification agree.
- A host running the brief's pipeline converges on every agent run without running any job.

**Non-Goals:**
- **Inferring on-demand from `Type=oneshot`.** A oneshot with `RemainAfterExit=yes` is a common way to run setup on deploy.
- **Socket-activated services.** They keep their own rules (quadlet-artifacts "Socket-activated containers" and "Socket-activated service verification"). A service that is both socket-activated and on-demand follows both, as D3 describes.
- **Opting a timer or path target out of on-demand**, for example a timer that starts a long-running service that should also start on deploy. No case for it has come up; adding `Activation=deploy` later would be additive.
- **Timer and path drop-ins.** core-ops manages drop-ins only for sockets, so the base unit's `Unit=` is the only source.

## Decisions

### D1. Recognition: an explicit marker plus timer and path targets
A desired `.container`'s runtime unit is on-demand when it has `[X-CoreOps] Activation=on-demand`, or when a desired, non-template `.timer` or `.path` names it (the last `Unit=` in the `[Timer]` or `[Path]` section, else `<stem>.service`).
- *Why both.* The timer rule covers `site-fetch` with no extra markup. The marker covers jobs that other jobs start, such as `site-deploy`, which a successful build starts. core-ops cannot see that trigger.
- *Template timers are ignored.* `backup@.timer` targets `backup@<instance>.service` per instance. That target is a template instance, and instances are already outside core-ops' activation.
- *Targets outside desired containers are ignored*, for example `site-build@main.service` or a unit core-ops does not manage. A `.timer` named after no desired container stays harmless.
- *Alternative*: the marker only. Rejected because it repeats on the service a fact its timer already states.
- *Alternative*: `Type=oneshot` implies on-demand. Rejected, see Non-Goals.

### D2. One pure resolver, shared by every consumer
`on_demand_units(units) -> BTreeSet<String>` returns runtime unit names. It is a pure function in `src/core/` that sits with the socket resolvers in `verify.rs`. Its input is the unit name, quadlet type and contents of each desired unit. The executable side builds that input from `DesiredState.workloads`, and the deterministic side from the snapshot's `unit_name`, `quadlet_type` and `contents` material fields.
- `Unit=` parsing is section-aware: only `[Timer]` and `[Path]` count. Whitespace around `=` is allowed, comment lines are skipped, and the last assignment wins, the same tolerance as the socket fix in 3.2.0.
- *Alternative*: a flag on `Workload` set at load time. Rejected because the deterministic planner works on snapshots, not workloads, and a second derivation could drift from the first.

### D3. Enforcement: extend the activation guard
After all passes, the guard in `plan_with_instance_restarts` also drops every `StartUnit` and `RestartUnit` whose runtime target is on-demand, unless the action carries `SOCKET_SERVICE_PRECONDITION`. That precondition marks the socket service pass starting a service that this plan stopped because its socket changed. Leaving that service down would change the host's running state as a side effect of a socket edit. `StopUnit` is never dropped, so removal and the socket bracket still stop the unit.
- This covers creation, change, config restarts, the created-socket service start, and the pass's start of an inactive service. That last start carries no precondition, so it is dropped.
- *Alternative*: exceptions inside `actions_for_diff`, the config pass and the socket pass. Rejected because that spreads one rule over four sites, and the guard pattern from templates already catches rules added later.

### D4. Recovery: excluded at the source
`workload_supports_runtime_recovery` returns false for on-demand units. With D5, a healthy on-demand unit no longer fails verification. A failed one does, but it must still not be started, so the filter is needed as well as the health rule.

### D5. Health: `LoadState` and `Result`
The unit query adds `LoadState,Result`. `ObservedUnit` gains `load_state` and `result` (both `Option<String>`, `None` when not queried, as in stubs). For an on-demand unit, verification passes when `load_state` is `loaded` and `result` is `success`. It fails with `unit not found` when the unit is not loaded, and with `last run failed: <result>` otherwise.
- *Why not `ActiveState`.* A successful oneshot is `inactive`, a running one is `activating`, and a unit systemd never loaded is also `inactive` (`systemctl show` exits 0). Only `LoadState` separates "never ran" from "the generator rejected the quadlet". `Result` names the failure (`exit-code`, `timeout`, `oom-kill`), which is what an operator needs.
- The extra properties are queried for every unit because they cost nothing in the same `systemctl show` call. Only on-demand verification reads them, so other units behave as before.
- `systemctl reset-failed` resets `Result` to `success`, which gives an operator a way to acknowledge a failure without running the job.

### D6. Deterministic plan: no restart, no recover
Using the snapshot's on-demand set, both restart passes skip on-demand objects, the way they skip templates. A verification failure of an on-demand object becomes `no_op`, not `recover`, with reason `on-demand unit's last run failed: <result>`. The drift loop then adds a `runtime_variance` record with `auto_action: false` and `attention_required: true`. Today's loop keys on `Recover`, so it gets an extra branch. Through the existing cause derivation for `no_op` entries with drift, the entry carries a `runtime_variance` cause in JSON. Human output prints the line from operator-output "Plan line for a failed on-demand unit" beneath the unchanged entry.
- *Alternative*: classify it `blocked`. Rejected because `blocked` means a missing prerequisite, and the summary counts it as blocked convergence.
- *Alternative*: keep `recover` but emit no start. Rejected because it repeats the phantom-restart defect fixed in 3.2.1, where plan says an action happens and apply does none.

### D7. Marker validation
`Activation=` is validated where quadlets are evaluated (`src/core/evaluate.rs`). Only `on-demand` is accepted, and only in `.container` quadlets. Other `[X-CoreOps]` keys in quadlets stay unvalidated. Rejecting them now could break source repositories that load today (constitution 9). A template container with the marker is accepted, and the marker has no effect there.

## Risks / Trade-offs

- [The Podman generator might reject or warn about `[X-CoreOps]` in a `.container`] → Podman's quadlet conversion keeps groups it does not own and systemd ignores `X-` sections. Task 1.1 confirms this on the VM's Podman before any code depends on it.
- [A long-running on-demand service in auto-restart after a crash reports `last run failed` until its restart succeeds] → This is correct while it is down. The next run re-verifies.
- [A failing job keeps the host not converged until it succeeds or someone runs `reset-failed`] → This was the user's decision, so a failed pipeline stays visible. Agent retries do not run the job.
- [Removing a timer turns its service back into an ordinary unit, which the next apply starts] → That follows from declarative state. The VM scenario does not cover it, and the planner unit tests do.

## Migration Plan

None. Hosts that run timer-driven containers today stop seeing the start and recover churn after the upgrade. Rollback restores the old behavior.

## Constitution Check

- **2 Declarative state is truth**: on-demand comes only from desired units (marker, timer or path), never from runtime observation.
- **4 Explicit effects and failure**: a failed run is reported with its `Result`, never silently retried.
- **5 Idempotence and convergence**: an on-demand unit that succeeded verifies whatever its active state, so repeated applies are no-ops.
- **7 Observability**: plan shows the failed run, and the drift record requires attention.
- **8 Safe defaults**: core-ops never runs a job outside its trigger, not even to recover it.
- **9 Conservative public evolution**: one new optional quadlet key. Existing repositories load unchanged.
- **10 Tests define the contract**: unit tests per rule, plus an accepted VM scenario (task 5.3).
