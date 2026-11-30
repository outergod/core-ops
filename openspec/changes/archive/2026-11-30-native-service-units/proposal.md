# Proposal

## Why

A service's `systemd/` directory rejects `.service` files (`systemd payload kind cannot accept file`), so a host job or daemon that needs no container has to be wrapped in a quadlet or run as `ExecStartPost=+…`. The field report in `docs/brief-on-demand-units.md` (point 5) names a plain native `.service` as the natural shape for such host jobs, provided it follows the on-demand activation policy. Points 1–4 of that report shipped in 3.1.0–4.0.0, so this is the last point, and the brief can be removed afterwards.

## What Changes

- `systemd/` accepts native `.service` units, including templates (`backup@.service`). They are written to the systemd unit directory with the ownership marker, and observed and removed like the other native units.
- A native service is activated like a container: started on create, restarted on change, recovered when inactive, stopped and removed on removal.
- A native service is on-demand, and therefore never started or restarted by core-ops, when a desired timer or path names it, or when it sets `[X-CoreOps] Activation=on-demand`. The marker is now accepted in `.service` units as well as `.container` quadlets. On-demand health (`Result=`) applies unchanged.
- A same-stem `.socket` makes a native service socket-activated, with the same rules as a socket-activated container.
- A native service whose `[Install]` names a target is installable: it is enabled on create and change, enabled again when found disabled, and disabled on removal.
- A native `<stem>.service` and a `<stem>.container` in the same selection fail with the existing runtime unit conflict.
- Not included: mount dependencies from `service.yaml` (they still edit only containers and pods), drop-in directories for native services beyond the existing merge rules, and protecting core-ops' own `core-ops.service` and `core-ops.timer` names.
- Housekeeping: `docs/brief-on-demand-units.md` is deleted, and `docs/follow-ups.md` drops its "Field Reports" link to the brief and the already resolved "Agent Guidance" item.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `source-layout`: "Systemd payload kind" and "Template stems by unit kind" accept `.service`. "Runtime unit names are unique across selected services" gains a native service scenario.
- `quadlet-artifacts`: "Supported artifact kinds", "Native unit placement", "Native unit ownership marker", "Stale native unit discovery" and "Runtime verification of units" include `.service`. "Socket-activated containers" also covers native services.
- `reconciliation`: "Action ordering by artifact kind" ranks native services.
- `unit-activation`: "On-demand unit recognition", "Activation marker validation" and "Installable native units" include native services.

## Impact

- `src/core/types.rs`: a `QuadletType::Service` variant, plus every exhaustive match over the type (`src/cli/report.rs` labels, the test helpers).
- `src/io/quadlet.rs`, `src/io/repo.rs`: parse `.service`, accept it in the systemd payload kind and as a template stem, and inject the marker.
- `src/io/observed.rs`, `src/io/apply.rs`: discover marked or desired services in the unit directory, and resolve their directory on write and removal.
- `src/core/planner.rs`, `src/core/verify.rs`, `src/core/evaluate.rs`, `src/core/unit.rs`: ordering rank, socket pairing, on-demand recognition, marker validation and installability.
- Bundled skill `skill/core-ops-source-repo/SKILL.md`: `.service` in the dispatch table and the on-demand section.
- Tests: loader, planner, verification and apply-stub tests, plus an accepted VM scenario.
- No CLI or file-format change. Plan and apply output show native services as `service/<name>.service`.

## Release

- Intent: minor
- Note: `systemd/` now accepts native `.service` units, activated like containers: on-demand when a managed timer or path names them or they set `[X-CoreOps] Activation=on-demand`, socket-activated by a same-stem socket, and enabled when their `[Install]` names a target.
