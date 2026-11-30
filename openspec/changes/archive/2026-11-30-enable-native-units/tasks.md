## 1. Recognition and observation

- [x] 1.1 Add a pure `is_installable_unit` (name, type, contents) in `src/core/unit.rs` (design D1). Verify with unit tests for every scenario of unit-activation "Installable native units", plus `WantedBy = timers.target` with spaces, a commented-out `WantedBy=`, an empty `WantedBy=`, and `.mount`/`.automount` with `WantedBy=`.
- [x] 1.2 Add `unit_file_state: Option<String>` to `ObservedUnit`, fill it from the `UnitFileState` that `query_unit_state` already reads, and update the literals (design D3). Verify with a `systemctl` stub test that `masked`, `disabled`, `enabled` and `static` come through unchanged, and that `cargo test` still passes.

## 2. Planning and boundaries

- [x] 2.1 Allow `EnableUnit` and `DisableUnit` in `enforce_plan_boundaries` (reconciliation "Supported mutation actions"). Verify with a boundaries test for both scenarios, and a test that an `Unknown` action is still rejected.
- [x] 2.2 Emit `EnableUnit` and `DisableUnit` in `actions_for_diff` as in design D2, and extend the template activation guard to them (D6). Verify with `tests/unit/test_planner.rs` cases for every scenario of unit-activation "Native unit enable and disable lifecycle": action order for the new timer and the removed timer, no step for a container, and no step for `backup@.timer` when added, changed or removed.

## 3. Apply

- [x] 3.1 In `src/io/apply.rs`, run `EnableUnit` as `systemctl reenable <unit>` and `DisableUnit` as `systemctl disable <unit>` in phase 1. Add `--no-reload` when reloads are disabled. Count the new steps in `remaining_step_counts` and report a failure under the unit's entry (design D2, D5). Verify in `tests/integration/test_unit_lifecycle.rs` with a call-logging `systemctl` stub:
  - Adding a timer logs `daemon-reload`, `reenable site-fetch.timer`, `start site-fetch.timer` in that order.
  - Removing it logs `stop`, `disable`, then the file is gone.
  - With `--no-reload`, the call is `reenable --no-reload site-fetch.timer`.
  - A failing `reenable` aborts apply with the failure under `timer/site-fetch.timer`.

## 4. Verification and recovery

- [x] 4.1 Add the enablement checks to `verify_workload` (unit-activation "Enablement verification", design D4). Verify with `tests/unit/test_verification.rs` cases for all three scenarios, and for an inactive, disabled timer that reports `unit not active: Inactive`.
- [x] 4.2 Add `EnableUnit` recovery in `augment_plan_with_recovery_actions`, and skip `StartUnit` recovery for masked units (unit-activation "Enablement recovery"). Verify with `reconcile_apply` tests with stubbed dependencies for every scenario of the requirement, and with a `tests/integration/test_plan.rs` case showing the `recover` entry and its cause.

## 5. Documentation and VM scenario

- [x] 5.1 Document in `skill/core-ops-source-repo/SKILL.md` that native units with `[Install]` are enabled, re-enabled on drift and disabled on removal, and that masking a unit opts it out.
- [x] 5.2 Add the fixture `tests/fixtures/verification/repos/native-enable-history/` (layered format, host `test-vm`).
  - `enable-v1`: service `ticker` with:
    - `quadlet/ticker.container`, `Type=oneshot`, on-demand through its timer;
    - `systemd/ticker.timer` with `OnBootSec=1h`, `Unit=ticker.service` and `[Install] WantedBy=timers.target`.
  - `enable-v2`: the same without `ticker.timer`.

  Add `tests/fixtures/verification/scenarios/accepted-native-unit-enablement.yaml` (`source: accepted`, classes `regression_detection` and `reboot_resilience`).
  - Steps:
    1. Init `enable-v1`, apply, then reboot and wait until the guest is ready.
    2. Check `systemctl is-active ticker.timer` before any further apply.
    3. Run `systemctl disable ticker.timer`, then apply.
    4. Init `enable-v2` with `force: true`, then apply.
  - Assertions:
    - The first apply converges and `systemctl is-enabled ticker.timer` prints `enabled`.
    - The timer is active after the reboot.
    - The apply after the manual disable converges and the timer is `enabled` again.
    - The `enable-v2` apply converges, and `/etc/systemd/system/timers.target.wants/ticker.timer` no longer exists.
  - Verify with a passing `core-ops-verify run --scenario <file>` on ulthar, and with a 3.3.0 `core-ops` failing the after-reboot and `is-enabled` assertions.

## 6. Gates

- [x] 6.1 Run `cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release` and verify it succeeds.
- [x] 6.2 Run `cargo test` and verify it passes.
- [x] 6.3 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [x] 6.4 Run `nix develop -c openspec validate enable-native-units --strict` and verify it reports the change as valid.

## Workflow follow-up

- [x] 7.1 Run `openspec archive enable-native-units`, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`, and verify that the version becomes 3.4.0.
