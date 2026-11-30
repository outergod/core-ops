# Design

## Context

See proposal.md (Why) for the field failure. Current state:

- **Planner** (`src/core/planner.rs`, `actions_for_diff`):
  - A changed `.socket` gets write, daemon-reload and `RestartUnit <socket>`. If a same-stem container is desired, it also gets `StartUnit <stem>.service` (`should_start_service_for_socket`).
  - An added or changed socket drop-in gets write, daemon-reload and `RestartUnit <owning socket>` (`should_restart_socket_for_dropin`).
  - When a drop-in and its base socket both change, the socket is restarted twice.
  - A socket-activated container change emits `RestartUnit <stem>.service` (`should_restart_service_for_container`).
  - Config-driven restarts are a separate pass after all diff actions. They are gated on observed active state.
- **Apply** (`src/io/apply.rs`) runs in two phases:
  - Phase 1 runs prepare, write, remove, **stop** and reload in plan order.
  - Phase 2 runs start and restart in plan order. It skips a start whose target an earlier start or restart named (reconciliation "Deferred unit activation").
  - `.service` targets resolve verbatim, so a plan can already target `app.service` directly.
- **Plan and apply** both build the executable plan from an observation taken at the start of the command (`reconcile_plan`, `reconcile_apply`). Human and JSON plan output renders the deterministic per-object plan, not the executable steps.
- **Observed state** (`src/io/observed.rs`, `read_systemd_units`) queries only the runtime units of observed workloads. A `Service=` that names a unit no managed artifact produces is never queried.
- **Service resolution** already exists in `src/core/verify.rs` as `effective_socket_target_service`, the 2.1.1 verifier fix. It reads the base socket, then the desired `SocketDropIn` workloads under `<socket>.d/` sorted by file name. The last assignment wins, and an empty `Service=` resets to `<stem>.service`. It is specified as quadlet-artifacts "Socket-activated service verification".
- **systemd constraint**: starting an `Accept=no` socket fails with `Socket service X already active, refusing` unless its service is dead, failed or auto-restarting. `restart` is stop plus start, so it fails the same way. Stopping a socket with an active service is allowed. `Accept=yes` sockets have no bound service and are not affected.

## Goals / Non-Goals

**Goals:**
- Applying a created or changed socket succeeds whether its service runs or not, and leaves the service in the state it was in before.
- `plan` and `apply` derive the same executable steps from the same host state.
- On-demand services are never started by a socket change.

**Non-Goals:**
- **`Service=` retargeted in the same change** and the **activation race**. See Follow-ups.
- **Removing socket drop-ins** that were dropped from desired state. See D7.
- **Plan/apply disagreement about restarts of stopped consumers** (reconciliation baseline D22, operator-output D17). This change does not touch the deterministic classification.

## Decisions

### D1. One start or restart per created or changed socket
The socket set holds every socket that has a base-unit `Add` diff (created), or is observed on the host and has a base-unit `Change` diff or an `Add` or `Change` diff for one of its desired drop-ins. Each socket in the set gets exactly one start or restart, carried by the first diff in plan order that touches it: a `RestartUnit` from a drop-in diff, otherwise the socket diff's `StartUnit` (create) or `RestartUnit` (change). Drop-ins rank before sockets, so the drop-in diff carries it when both are touched, and the socket diff's own start or restart is dropped. Today a new socket with a new drop-in gets both, and apply's deferred-start deduplication hides the duplicate.
- *Created sockets in scope.* A socket added to a running service, for example moving a running container to socket activation, is refused by systemd just like a changed one, and runtime recovery then retries the refused start on every run. It needs the same bracket, so the set includes it.
- *Alternative*: one restart per diff, as today. Rejected because restarting twice is pointless churn, and the spec requires exactly one restart.

### D2. Reuse the verifier's `Service=` resolution, evaluated on desired state
`effective_socket_target_service` becomes shared within the crate, and the planner and the observation code call it. The function itself does not change. It runs on the desired socket and its desired drop-ins, because after the daemon-reload in the same plan systemd evaluates the new definition.
- *Alternative*: a second parser in the planner. Rejected because the resolutions would drift apart; the 2.1.1 fix exists because resolution was wrong once.
- *Alternative*: resolve from the files on the host. Rejected because they are stale after the reload. This only differs when `Service=` itself is retargeted, which is a non-goal.

### D3. "Service active" is decided at plan time from observed state, and observation covers the service
`read_systemd_units` also queries the resolved service of each desired socket, unless an observed workload already covers that unit. A unit that is not found counts as inactive, which is the existing mapping. The planner treats the service as active only when its observed `ActiveState` is `active`. `failed` and anything else count as not active. `plan` and `apply` each build the executable plan from the observation at the start of the command, so the same host state yields the same steps. The bracket follows the convention of the executable plan, where steps are gated on runtime state (as config-driven restarts are). It does not follow the deterministic classification. The per-object plan entries stay independent of runtime state and unchanged, so this introduces no new plan/apply disagreement. D22 is left as it is.
- *Alternative*: check `systemctl is-active` in apply right before the restart. Rejected for three reasons. It puts a decision in the imperative shell that `plan` cannot show. It repeats the D22 pattern ("Plan classifies a restart for a stopped consumer, but apply executes none"). And it still leaves a window before the restart.
- *Alternative*: always stop the service and start it only if it was active. Rejected because it contradicts the decided behavior for inactive services. It also does not close the activation race: the stop runs in phase 1, and the old socket keeps listening until phase 2.
- *Alternative*: treat an unobserved service as inactive. Rejected because a socket whose `Service=` names a unit that no managed container produces would still fail exactly as reported.

### D4. Represent the sequence with existing actions: the stop inside the diff, the start in a post-diff pass
The plan represents the sequence with existing actions only:
- **Stop**: for each service with an active state whose socket is in the socket set, `StopUnit <service>` (runtime name, for example `traefik.service`) is emitted once. It goes into the diff actions of the first diff that triggers a start or restart of one of its sockets, after write and reload and before that diff's socket action.
- **Start**: a socket service pass after all diff actions and before config-driven restarts emits at most one start-or-restart per affected service. It emits `RestartUnit <service>` if a container diff would have restarted the service, and otherwise `StartUnit <service>` if the service was active or a created socket's same-stem container requires the start (D5).
- **Moved starts**: a start or restart of an affected service that a container diff or a created socket's diff would emit is dropped from that diff, so that it cannot run before the socket action and runs only once.

Execution under the existing apply:
- The stop runs in phase 1. The socket restarts run in phase 2 at their diff positions, and the service pass runs after them.
- The service therefore stays down until every changed socket that activates it is restarted, as with `http.socket`, `https.socket` and `traefik.socket` all activating `traefik.service`.
- The deferred start deduplication cannot skip the pass start, because no earlier phase-2 action names that service.
- No new mutation type is introduced, so reconciliation "Supported mutation actions", "Deferred unit activation" and plan boundaries stay as they are.
- quadlet-artifacts "Unit lifecycle on change" still holds: a changed container's service is still restarted, only later in the plan.
- reconciliation "Action ordering by artifact kind" still holds:
  - the moved action is emitted by the post-diff pass, not by the container diff;
  - the remaining diff actions stay contiguous;
  - that requirement's text is already at 465 of 500 characters, so the ordering is stated in the socket-specific quadlet-artifacts "Socket restart ordering".

Alternatives considered:
- *A compound `RestartSocket` action executed back-to-back in phase 2.* It would close the activation window. Rejected for this change: it adds a mutation type (and with it boundaries, apply events and the supported-actions requirement) and changes "Deferred unit activation".
- *Start the service inside the socket's own diff.* Rejected because the second of two sockets activating the same service would then be refused.
- *Leave the container's restart in its diff.* Rejected because phase 2 would restart the service (container rank 7) before the socket restart (socket rank 9), and systemd would refuse the restart.

### D5. A changed socket no longer starts its same-stem service unconditionally
On socket change, `should_start_service_for_socket` no longer applies. The restart sequence decides instead. On socket create it still applies, but its start moves to the socket service pass (D4). When the service was active, that one start also closes the bracket, so the service is started once.
- *Alternative*: keep the unconditional start. Rejected because it starts an on-demand service on every socket change, against the decided behavior.

### D6. The restart sequence counts as a restart for config-driven deduplication
The set of already restarted units in the config-restart pass includes every service that the socket service pass starts or restarts. An active consumer whose socket and config both change is therefore stopped and started once.
- *Alternative*: allow the extra config-driven restart. Rejected because it bounces the service twice.

### D7. Removed socket drop-ins are not folded in
The follow-up defect "A socket drop-in removed from desired state is never observed or removed" is left for a separate change. The defect is in observation, not in the restart path. `read_socket_dropins` observes only desired drop-in names, and drop-ins carry no ownership marker. Fixing it needs an ownership model, and both candidates have costs that do not belong in this change:
- **A marker in each written drop-in**: every existing drop-in becomes a `Change` once, which restarts every socket on upgrade.
- **Baseline-driven observation**: it breaks reconciliation "Deterministic action classification" (classification depends only on desired versus observed state) and does not work for stateless runs.

It would also reverse quadlet-artifacts "Socket drop-in placement", which deliberately leaves operator-authored and source-removed drop-ins alone. The planner's drop-in `Remove` path is unreachable today, but it will route its socket restart through the same socket set. A follow-up then only needs to add observation and ownership.
- *Alternative*: fold the fix in with a marker. Rejected because of the one-time restart storm and the requirement reversal.

### D8. Plan shows the stop and start on the socket's entry
The entry of each created or changed socket, or socket drop-in, whose diff triggers a bracket carries `activated_service` (`unit`, `disposition` `stop_start`), and human plan prints one line beneath it (operator-output "Plan entry activated service", "Plan activated service line"). The field is filled from the executable plan's bracket, which `plan` already computes from the same observation, so plan shows exactly the steps apply runs. Entry actions and summary counts stay unchanged, and the service gets no entry of its own, because it may be unmanaged (quadlet-artifacts "Socket service runtime state is observed"). Apply reports the steps under the first entry that carries them, as `support-template-quadlets` does for template instances. "Plan JSON document" lists the optional entry fields, so this change adds `activated_service` there next to `instances`.
- *Alternative*: execution steps without plan output, as first drafted. Rejected: plan is what the operator gets, and a stopped service is disruption worth showing.
- *Alternative*: add a socket-to-service dependency edge so the service shows as `restart`. Rejected because the deterministic classification ignores runtime state. An inactive service would then show a restart that apply never runs, which is D22 and D17 again.

### D9. Templates stay out of the sequence
`support-template-quadlets` (v3.1.0) ends `plan_with_instance_restarts` with an activation guard that drops every start, restart or stop whose target resolves to a template unit (unit-activation "Templates are never activated"). A template socket such as `app@.socket`, or a drop-in under it, is therefore never started or restarted, so it brackets nothing: the planner skips template sockets when resolving services. The guard alone is not enough, because a template socket may set `Service=` to a non-template unit; the guard would drop the socket restart but keep a stop and start of that service, bouncing it without restarting any listener (found in review of PR #53). A non-template socket whose `Service=` names a template unit still relies on the guard, which drops the stop and start of that unit and keeps the socket restart. `activated_service` is filled from the action list after the guard, so it never names an action the guard removed. Template instance stops and restarts carry the `template instance of` precondition and are not socket services.
- *Alternative: rely on the guard only*, as first designed. Rejected for the `Service=` case above.

### D10. Accepting sockets get no bracket
A socket whose `Accept=` resolves to true (last assignment across the base unit and its desired drop-ins, as for `Service=`; an empty assignment resets to `no`) is still started or restarted once, but resolves no service: no stop, no start and no observation of `<stem>.service` (quadlet-artifacts "Accepting sockets activate no shared service"). systemd starts one instance per connection for such a socket, does not refuse its start because of an active same-stem service, and rejects `Service=` alongside `Accept=yes`. Found in review of PR #53: the first version bracketed an unrelated active `echo.service`.
- *Alternative*: leave the bracket, since the restart still succeeds. Rejected because it stops and starts an unrelated service for no reason.

## Risks / Trade-offs

- **[Activation race]** See Follow-ups (a).
- **[Downtime]** The service is down from the phase-1 stop until the phase-2 start. → This is inherent to the systemd constraint and matches the manual recovery. The remaining phase-1 work is file writes and reloads.
- **[Extra queries]** Observation runs one more `systemctl show` per distinct socket service that no workload covers. → Negligible.
- **[Rendering coupled to the executable plan]** `activated_service` is read from the executable plan, not the deterministic classification. → Both come from one observation per command, so they cannot disagree; a renderer test pins the field against the planned `StopUnit`.

## Follow-ups

Out of scope for this change, recorded in `docs/follow-ups.md` when it lands (tasks.md). In each case apply fails fast with systemd's error, as today, and the host is no worse off than before:

- **(a) Activation race.** A connection re-activates the service between the phase-1 stop and the phase-2 socket restart, or the service is in a transitional state (`activating`, `deactivating`, `reloading`) that observation maps to inactive. The socket restart is refused. A re-run does not retry it, because the socket files already match and the old listener still verifies, so the operator restarts the socket by hand. Fix: an atomic compound step once "Deferred unit activation" settles.
- **(b) `Service=` retargeted in the same change.** The previously activated service keeps the listening descriptors, so the socket may fail to bind until the operator stops the old service.

## Migration Plan

No state, file-format or CLI change. Upgrading changes behavior only on the next plan that touches a socket. Rolling back to the previous release restores the old direct restart.

## Constitution Check

- **1 Functional core, imperative shell**: the bracket is decided in the pure planner from observed state. Observation in `src/io/observed.rs` only gathers one more unit state. Apply is unchanged.
- **2 Declarative state as truth**: the activated service is resolved from desired state.
- **3 Simplicity**: no new action type and no new abstraction. One existing resolver is shared.
- **4 Explicit effects and failure**: the stop and start are explicit plan actions. A refusal still fails apply fast with systemd's stderr.
- **5 Idempotence and convergence**: the next run has no socket diff, so it emits no bracket. A running service stays running, and an on-demand service stays inactive and verifies through its active socket.
- **7 Observability**: plan shows the service stop and start on the socket's entry, and apply reports them there (D8).
- **8 Safe defaults**: an inactive on-demand service is never started by a socket change.
- **9 Conservative public evolution**: one optional plan-entry field (`activated_service`); no CLI or file-format change and no existing field changes.
- **10 Tests define the contract**: unit and integration tests plus three accepted VM scenarios (tasks.md).
- **13 Release governance and intent**: `Intent: minor`: changed socket behavior for created and changed sockets and a new optional plan-entry field.
