# Proposal

## Why

When a socket is created or changed, `plan` classifies every unchanged unit that references it (`Sockets=`, `After=`, `Requires=`, `Wants=`) as `restart` ("dependency changed: socket/…"). Apply then reports that unit as `restarted` and counts `1 restart`. But the executable plan never restarts it. Since socket-restart-sequence, the socket's own entry carries `activated_service` for an active service (stop, then start), and an inactive service is left alone. So plan contradicts itself for an active service and misreports an inactive one. All `accepted-socket-restart-*` VM runs of 3.2.0 show `[↻] container/frontend.container restarted` for both service states.

## What Changes

- A socket dependency no longer reclassifies a `no_op` object as `restart`. Every other dependency still does.
- As a result, an unchanged consumer of a created or changed socket stays `no_op` in `plan` and `apply`. The summary counts no restart for it, and apply reports no `restarted` event for it.
- What happens to the service a socket activates stays as it is: quadlet-artifacts "Socket start and restart sequence" decides, and the socket entry's `activated_service` shows it.
- Not included: the remaining plan/apply disagreement for stopped consumers of config changes (reconciliation baseline D22, operator-output D17).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `quadlet-artifacts`: new requirement "Socket changes restart no dependents", a socket-specific exception to reconciliation "Dependency-driven restart classification" (whose text stays unchanged; it is at 498 of 500 characters).

## Impact

- `src/core/planner.rs`: `plan_deterministic_reconciliation_with_runtime` / `restart_trigger_dependency` skip dependencies that are sockets.
- Tests: `tests/unit/test_planner.rs` (deterministic classification) and `tests/integration/test_plan.rs` (plan JSON and summary). The two `accepted-socket-restart-*` scenarios gain an assertion that no container restart is reported.
- No CLI, file-format or JSON schema change. A plan entry's `action` value changes from `restart` to `no_op` for the affected consumers.

## Release

- Intent: patch
- Note: Plan and apply no longer report a socket's unchanged consumer as restarted when the socket changes; the socket entry's `activated_service` shows what happens to its service.
