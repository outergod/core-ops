## 1. Kind and loading

- [x] 1.1 Add `QuadletType::Service`, map `.service` in `parse_quadlet_name`, accept it in `PayloadKind::Systemd` and in `validate_template_name`, include it in `is_native_unit_type`, and settle every exhaustive match (report labels `service`, `WriteUnit`/`RemoveUnit`, test helpers) (design D1). Verify with loader tests for every new scenario of source-layout "Systemd payload kind", "Template stems by unit kind" and "Runtime unit names are unique across selected services", and a unit test that `relay.service` with `WantedBy=multi-user.target` is installable (unit-activation "Installable native units").
- [x] 1.2 Inject the ownership marker into native services in `workload_from_artifact` (design D3). Verify with a loader test that the desired `cleanup.service` starts with `# managed-by: core-ops` (quadlet-artifacts "Native unit ownership marker").

## 2. Observation and apply

- [x] 2.1 Read desired or marked `.service` files in `read_native_passive_units`, and skip `.service` files in `read_quadlet_dir` (design D2, D3). Verify with stub tests for quadlet-artifacts "Stale native unit discovery": a marked leftover service is planned for removal, an unmarked `sshd-keygen.service` and a `legacy.service` in the Quadlet directory are neither observed nor removed.
- [x] 2.2 Route `service` to the systemd unit directory in `target_dir_for_workload` and `target_dir_for_name`, and make removal in the systemd unit directory delete only the exact unit file (design D3, D4). Verify in `tests/integration/test_unit_lifecycle.rs` that applying `cleanup.service` writes it to the unit directory, and that removing it deletes the file and leaves an existing `cleanup.service.d/10-local.conf` in place, also for a `.timer` with a `.timer.d/` directory.

## 3. Activation rules

- [x] 3.1 Add `is_service_like` and use it for socket pairing, the socket service pass and the ordering ranks (design D5, D6). Verify with `tests/unit/test_planner.rs` cases: a new native service is written, reloaded and started; a changed one is restarted; the new `echo.socket` with a new native `echo.service` starts the socket and then the service once; a changed socket-paired native service is restarted once; and `cleanup.service` sorts before `cleanup.timer` on create and after it on removal (reconciliation "Action ordering by artifact kind").
- [x] 3.2 Extend on-demand recognition (`on_demand_units`, `on_demand_objects`) and `validate_activation_marker` to native services, with the new message (design D7). Verify with tests for both new scenarios of unit-activation "On-demand unit recognition" (no start on create or change, no recovery start, `Result=` health), the reworded "Marker on a volume" scenario, and a native template `backup@.service` with the marker staying a template.
- [x] 3.3 Document native services in `skill/core-ops-source-repo/SKILL.md`: `.service` in the dispatch table and allowed extensions, the on-demand section and the enablement section. Verify that `cargo test --test mod skill` passes.

## 4. VM scenario

- [x] 4.1 Add the fixture `tests/fixtures/verification/repos/native-service-history/` (layered format, host `test-vm`, service `hostjobs`):
  - `svc-v1`:
    - `systemd/relay.service`: a long-running `ExecStart=/usr/bin/sleep infinity` with `[Install] WantedBy=multi-user.target`;
    - `systemd/cleanup.service`: `Type=oneshot` that appends a line to `/var/tmp/native-service/runs`;
    - `systemd/cleanup.timer`: `OnBootSec=1h` and `Unit=cleanup.service`.
  - `svc-v2`: `relay.service` and `cleanup.service` with a changed `Environment=`.
  - `svc-v3`: `svc-v2` without `relay.service`.

  Add `tests/fixtures/verification/scenarios/accepted-native-service-units.yaml` (`source: accepted`, classes `convergence`, `idempotency` and `reboot_resilience`).
  - Steps:
    1. Init `svc-v1`, apply, apply again.
    2. Reboot and wait until the guest is ready.
    3. Init `svc-v2` with `force: true`, then apply.
    4. Create `/etc/systemd/system/relay.service.d/10-local.conf`, init `svc-v3` with `force: true`, then apply.
  - Assertions:
    - Both v1 applies converge, `relay.service` is active and enabled, `cleanup.service` is loaded and has never run, and `cleanup.timer` is active.
    - After the reboot, `relay.service` is active before any further apply.
    - The v2 apply converges, `relay.service` has a new invocation ID, and `cleanup.service` still has not run.
    - The v3 apply converges, `/etc/systemd/system/relay.service` is gone, `relay.service.d/10-local.conf` is still there, and `relay.service` is inactive.
  - Verify that `cargo test --test mod verification_cli` passes, and that `core-ops-verify run --scenario <file>` passes on ulthar. Socket pairing of native services has no VM step, because it reuses the socket rules that `accepted-socket-*` scenarios already prove on a host; the planner tests in 3.1 cover the pairing.

## 5. Housekeeping

- [x] 5.1 Delete `docs/brief-on-demand-units.md` (all five points are now addressed). In `docs/follow-ups.md`, remove the "Field Reports" entry that links it and the "Agent Guidance" item that #39 already resolved, keep the `detect-config-file-misattribution` item, and commit the file. Verify with `git grep -n brief-on-demand-units -- docs` printing nothing.

## 6. Gates

- [x] 6.1 Run `cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release` and verify it succeeds.
- [x] 6.2 Run `cargo test` and verify it passes.
- [x] 6.3 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [x] 6.4 Run `nix develop -c openspec validate native-service-units --strict` and verify it reports the change as valid.

## Workflow follow-up

- Run `openspec archive native-service-units`, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`, and check that the version becomes 4.1.0.
