# Proposal

## Why

core-ops starts the native units it manages but never enables them, so their `[Install]` section has no effect. A timer is pulled in by nothing but `WantedBy=timers.target`, so after a reboot it does not run until the next apply starts it again (field report in `docs/brief-on-demand-units.md`, point 3: `systemctl is-enabled` reports `disabled` for the sockets core-ops manages on `matrix`). With on-demand activation in 3.3.0, the brief's pipeline depends on exactly such a timer.

## What Changes

- A native unit (`.socket`, `.timer`, `.path`, `.target`, `.mount`, `.automount`) is **installable** when its `[Install]` section sets `WantedBy=`, `RequiredBy=`, `UpheldBy=` or `Alias=`.
- An installable unit is enabled when it is created or changed: apply runs `systemctl reenable <unit>` after the write, so changed `[Install]` targets replace the old links. A change that removes the installable `[Install]` runs `systemctl disable <unit>`. Removing a native unit runs `systemctl disable` after its stop and before its file is deleted.
- Enabling never starts a unit. Starts and stops keep their current rules.
- Verification also requires an installable unit to be enabled. A unit that is disabled out of band fails with `unit not enabled: <state>`, the plan classifies it `recover`, and apply enables it again. A masked unit fails with `unit masked`, and core-ops neither unmasks nor starts it.
- Quadlets are not affected, because Podman's generator already applies their `[Install]` at boot. Templates are never enabled or disabled.
- `apply --no-reload` passes `--no-reload` to `enable` and `disable`.
- **BREAKING** (intent major): this removes the quadlet-artifacts contract "No unit enable or disable", which operators could rely on to manage enablement by hand. core-ops now overrides a manual disable of an installable unit. On the first apply after the upgrade, every installable native unit that the host has not enabled shows up as `recover` and gets enabled. That is the intended fix for existing hosts, and no source change is needed.
- Not included: enabling template units through `DefaultInstance=` or per-instance enablement, `enable --now`, and native `.service` units (brief point 5).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `unit-activation`: new requirements for installable unit recognition, the enable and disable lifecycle, enablement verification and its recovery. Its purpose already names "how units are enabled".
- `quadlet-artifacts`: "No unit enable or disable" is removed. The disable step on removal lives in unit-activation, because "Unit lifecycle on removal" would exceed the requirement length limit with it.
- `reconciliation`: "Supported mutation actions" adds `systemctl reenable` and `systemctl disable`.

## Impact

- `src/core/boundaries.rs`: allow `EnableUnit` and `DisableUnit`.
- `src/core/planner.rs`: emit them in `actions_for_diff`, and extend the template activation guard to them.
- `src/io/apply.rs`: run `systemctl reenable` and `disable` in phase 1, honor `--no-reload`, and count and attribute the new steps in apply events.
- `src/io/observed.rs` and `src/core/types.rs`: keep the raw `UnitFileState` on `ObservedUnit`, so `masked` can be told apart from `disabled`.
- `src/core/verify.rs` and `src/core/reconcile.rs`: enablement verification and `EnableUnit` recovery.
- Bundled skill `skill/core-ops-source-repo/SKILL.md`: document that `[Install]` in native units now takes effect.
- Tests: planner, apply-stub, verification and recovery tests, plus an accepted VM scenario with a reboot.
- No CLI or file-format change. Plan JSON may contain `recover` entries for enablement.

## Release

- Intent: major
- Note: Native units with an `[Install]` section (timers, sockets, paths, targets, mounts) are now enabled on create and change, disabled on removal, and re-enabled when found disabled, so they survive reboots. core-ops no longer leaves their enablement to the operator: the first apply after upgrading enables every such unit that is not enabled or masked.
