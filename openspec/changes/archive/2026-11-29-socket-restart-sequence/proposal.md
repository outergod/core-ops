# Proposal

## Why

A changed `.socket` is restarted directly, even while its service runs, and a new `.socket` is started directly even when its service already runs. systemd refuses to start a socket whose service is active, so the apply fails halfway and the old listener stays in place (field report in `docs/brief-on-demand-units.md`, point 4: `ListenStream=` change on `traefik.socket` while `traefik.service` runs). Operators recover by hand: stop the service, start the socket, start the service. For a new socket, runtime recovery retries the refused start on every run until they do.

## What Changes

- A socket that is created, or that already exists on the host and whose base unit changed or one of whose drop-ins was added or changed, is started or restarted exactly once per plan.
- Before that restart, core-ops resolves the service the socket activates. It uses the same rule as the verifier: the last `Service=` across the base unit and its desired drop-ins in file-name order, else `<socket-stem>.service`.
- If that service was active before apply, the plan stops it before the socket start or restart and starts it again afterwards. If it was not active, the plan starts or restarts only the socket. Socket activation starts the service on demand.
- A changed socket no longer starts its same-stem container's service unconditionally. That start stays for newly created sockets only, and is emitted once even when the stop/start bracket also starts the service.
- Every start or restart of such a service runs after the restarts of all sockets that activate it, and at most once. This covers the case where several sockets activate one service, the case where the service's container also changed, and config-driven restarts.
- Observed state also includes the runtime state of each desired socket's service, even when no managed artifact owns that service. Otherwise the plan cannot tell whether the service runs.
- `plan` shows the bracket: the socket's entry carries `activated_service` in JSON and a `service <unit> will be stopped for the socket change and started again` line in human output. Apply reports the stop and start under that entry.
- Not included: removing a socket drop-in that was dropped from desired state (follow-up candidate in `docs/follow-ups.md`). design.md explains why.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `quadlet-artifacts`: new socket-specific requirements for the start and restart sequence (created and changed sockets), its ordering and the observation of the socket's service. "Socket drop-in changes restart the socket" now refers to the restart sequence. "Socket-activated containers" limits the unconditional service start to created sockets.
- `operator-output`: new requirements for the `activated_service` entry field, its human plan line, and apply attribution of the service steps to the socket's entry.
- `reconciliation`: "Config restart deduplication" omits a config-driven restart when the socket restart sequence already starts the workload again.

## Impact

- `src/core/planner.rs`: the socket set for created and changed sockets, the stop/start bracket, the held-back service starts and restarts, and deduplication.
- `src/core/verify.rs`: the `Service=` resolution (`effective_socket_target_service`) is shared with the planner and observation code. Its semantics stay the same.
- `src/io/observed.rs`: queries the resolved service of each desired socket.
- `src/io/apply.rs`: no change in behavior. The existing two-phase execution already runs stops in plan order before the deferred starts and restarts.
- Tests: `tests/unit/test_planner.rs`, `tests/integration/test_quadlet_artifacts.rs`, `tests/integration/test_plan.rs`, and three new accepted VM scenarios with a fixture repository.
- `src/core/types.rs` (plan entry type) and `src/cli/report.rs` (plan and apply rendering): the `activated_service` field and line, and apply progress attribution.
- One additive, optional plan-entry field. No CLI or file-format changes.

## Release

- Intent: minor
- Note: Adding or changing a `.socket` whose service is running no longer fails apply: core-ops stops the service, (re)starts the socket and starts the service again, shown as `activated_service` in plan.
