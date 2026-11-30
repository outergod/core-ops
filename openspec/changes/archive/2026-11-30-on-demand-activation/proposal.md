# Proposal

## Why

core-ops assumes every quadlet runs for a long time. A run-once unit that something else triggers, such as a timer or another job, is therefore started on deploy, and its intended `inactive` state after a successful run is "recovered" by starting it again on every apply. The job runs outside its schedule on every run, and the host never reports converged (field report in `docs/brief-on-demand-units.md`, point 2: `site-fetch.service` behind `site-fetch.timer`, `site-deploy.service` started by a build).

## What Changes

- A container is **on-demand** when its quadlet declares `[X-CoreOps] Activation=on-demand`, or when a desired, non-template `.timer` or `.path` names its runtime unit in `Unit=` (by default `<stem>.service`).
- core-ops writes, reloads and removes an on-demand unit as usual, but never starts or restarts it: not on create, change, config change or socket creation, and not as runtime recovery. It still stops the unit when the quadlet is removed or when a socket change requires it. A running service that a socket change stopped is started again, as today.
- An on-demand unit is healthy when systemd loaded it and its last run succeeded (`Result=success`), whatever its active state. A failed last run fails verification with `last run failed: <result>`, and apply reports the host as not converged. core-ops does not start the unit; the failure clears on the next successful run or `systemctl reset-failed`.
- The plan does not classify an on-demand unit as `recover` or as a dependency-driven `restart`. A failed run shows as a `no_op` entry with a runtime-variance drift record that requires attention but has no automatic action.
- Any other `Activation=` value, or `Activation=` in a quadlet other than `.container`, fails the load.
- Not included: enabling timers (`enable-native-units`, brief point 3), native `.service` units (brief point 5), and an opt-out for the implicit timer and path rule. Template instances are already outside core-ops' activation (support-template-quadlets).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `unit-activation`: new requirements for recognizing on-demand units, the on-demand activation guard, and their health check.
- `unit-activation`: the new requirements override "Runtime verification of units" and "Runtime recovery starts" for on-demand units, the way the template activation guard does for templates.
- `quadlet-artifacts`: "Unit lifecycle on create" and "Unit lifecycle on change" add on-demand units to their exceptions.
- `operator-output`: "Plan action vocabulary" keeps a failed on-demand unit `no_op`, and a new requirement prints its failed run beneath the entry in human plan output.
- `reconciliation`: "Config change restarts active consumers" and "Post-apply verification" now mention on-demand units. New requirements exempt them from restart classification and define the drift record for a failed run.

## Impact

- `src/core/unit.rs` or `src/core/verify.rs`: a shared on-demand resolver (marker plus timer and path `Unit=`).
- `src/core/evaluate.rs`: validation of `Activation=`.
- `src/core/planner.rs`: lifecycle exceptions, the extended activation guard, and the exemption from deterministic restart classification.
- `src/core/reconcile.rs`: no recovery of on-demand units.
- `src/core/verify.rs` and `src/io/observed.rs`: the unit query adds `LoadState` and `Result`, and on-demand units are verified by them.
- `src/core/types.rs`: `ObservedUnit` gains the load state and result.
- `src/cli/report.rs`: the human line beneath a failed on-demand entry.
- Bundled skill `skill/core-ops-source-repo/SKILL.md`: document the marker and the implicit rule.
- Tests: planner, verification and evaluation unit tests, plus an accepted VM scenario with a fixture repository.
- No CLI or file-format change. `[X-CoreOps] Activation=` is a new, optional quadlet key.

## Release

- Intent: minor
- Note: Run-once containers triggered by a managed timer or path, or marked `[X-CoreOps] Activation=on-demand`, are no longer started on deploy or recovered when inactive; a failed last run (`Result=`) is reported instead.
