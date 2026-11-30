# Tasks

## 1. Shared service resolution

- [x] 1.1 Make `effective_socket_target_service` in `src/core/verify.rs` callable from the planner and the observation code (crate-visible, semantics unchanged; design D2). Verify that the existing `socket_target_resolution_*` tests in `tests/unit/test_verification.rs` pass unchanged with `cargo test socket_target_resolution`.

## 2. Observe the socket's service

- [x] 2.1 In `src/io/observed.rs`, extend `read_systemd_units` to also query the resolved service of each desired socket when no observed workload already covers that unit; not-found maps to inactive (quadlet-artifacts "Socket service runtime state is observed", design D3). Verify with a test in `tests/integration/test_socket_dropins.rs` using a `systemctl` stub: a desired `http.socket` with `Service=legacy.service` and no `legacy` workload yields an observed `legacy.service` unit with the stubbed state, and observed workloads, the observed snapshot and `verify_state` results contain no `legacy` entry.

## 3. Planner restart sequence

- [x] 3.1 In `src/core/planner.rs`, compute the socket set (created socket, or observed socket with a base `Change` diff or a drop-in `Add`/`Change` diff) and emit exactly one start or restart per socket, carried by the first diff in plan order that touches it (design D1). Verify with `tests/unit/test_planner.rs` cases for "Base unit and drop-in change together", "Socket and its drop-in added together" (one socket action each) and "Socket added while its service is inactive" (start, no stop).
- [x] 3.2 Emit `StopUnit <service>` once per active resolved service, inside the first triggering diff after write and reload and before the socket start or restart. Then emit a socket service pass after all diff actions and before config-driven restarts, with at most one `RestartUnit <service>` (when a container diff would have restarted it) or `StartUnit <service>` (when it was active, or a created socket's same-stem container requires it). Drop starts and restarts of that service from container diffs and created-socket diffs, comparing runtime unit names (design D4). Verify with `tests/unit/test_planner.rs` cases for every scenario of "Socket start and restart sequence" and "Socket restart ordering": the active and inactive service, a failed service, a drop-in `Service=` override, a socket added to a running service, two sockets activating one service, and a container plus socket change in both service states.
- [x] 3.3 Stop `should_start_service_for_socket` from applying to socket changes; it now applies only to creation (design D5). Verify with a `tests/unit/test_planner.rs` case for "Socket changes while its container's service is inactive", verify that the existing "Socket created alongside its container" test still passes with `app.service` started once after `app.socket`, and that "Socket added to a running service" yields one stop and one start of `app.service`.
- [x] 3.4 Route the drop-in `Remove` path, unreachable today, and the drop-in `Add`/`Change` path through the same socket set, so that they follow the same sequence (design D7). Verify with the existing `plan_restarts_socket_when_socket_dropin_removed` and the new case "Drop-in changed while the service runs" in `tests/unit/test_planner.rs`.
- [x] 3.5 Add every service that the socket service pass starts or restarts to the config-restart deduplication set (reconciliation "Config restart deduplication", design D6). Verify with a `tests/integration/test_plan.rs` case for "Socket and consumed config change while the service runs": one stop, one start and no config-driven restart of `app.service`.
- [x] 3.6 Emit the bracket before the activation guard at the end of `plan_with_instance_restarts` (design D9). Verify with a `tests/unit/test_planner.rs` case where `app@.socket` and `app@.container` change while observed active: the plan has no action targeting `app@.service` or `app@.socket` beyond writes and reloads, and the deterministic plan has no `activated_service`.
- [x] 3.7 Skip the bracket and the service observation for a socket whose `Accept=` resolves to true, including from a drop-in (design D10). Verify with `tests/unit/test_planner.rs` cases (base unit, drop-in, drop-in resetting `Accept=`), a `tests/integration/test_socket_dropins.rs` case showing `echo.service` is never queried, and a `tests/integration/test_plan.rs` case with no `activated_service`.

## 4. Apply-level integration

- [x] 4.1 Add integration tests in `tests/integration/test_unit_lifecycle.rs` with a call-logging `systemctl` stub that reports per-unit `ActiveState`. For a changed `traefik.socket` with an active `traefik.service`, verify that the logged order is `daemon-reload`, `stop traefik.service`, `restart traefik.socket`, `start traefik.service`. For an inactive service, verify that only `restart traefik.socket` runs and there is no `start` or `stop` of `traefik.service`.
- [x] 4.2 Verify that a live `core-ops apply` against the stub in 4.1 exits 0, that its human output shows `socket/traefik.socket` `updated` and no entry for `traefik.service`, and that with the stub failing `start traefik.service` the failure block names `socket/traefik.socket` with `traefik.service` in its message and apply exits 1 (operator-output "Apply attributes activated service steps to the socket").

## 5. Plan output

- [x] 5.1 Add `activated_service` (`unit`, `disposition`) as an optional field on the plan entry type in `src/core/types.rs`, filled from the executable plan's bracket, after the activation guard, for the entry of each socket or socket drop-in that triggers it (design D8, D9), and list it in operator-output "Plan JSON document". Verify with `tests/integration/test_plan.rs` cases for every scenario of operator-output "Plan entry activated service", including that summary counts are unchanged and `traefik.service` has no entry.
- [x] 5.2 In `src/cli/report.rs`, print `service <unit> will be stopped for the socket change and started again` beneath such an entry, after the entry line and before diff evidence. Verify with a `tests/integration/test_plan.rs` human-output case for "Plan activated service line".

## 6. Accepted VM scenarios

- [x] 6.1 Add the fixture repository `tests/fixtures/verification/repos/socket-restart-history/` with revisions `listen-v1` and `listen-v2`. `listen-v1` holds a socket-activated `frontend.container` and `frontend.socket` with `ListenStream=18080`, modeled on `socket-activated-history/frontend-v1`. `listen-v2` is identical except for `ListenStream=127.0.0.1:18081`. Verify that `core-ops plan --source-repo <revision dir> --host test-vm` renders each revision without error.
- [x] 6.2 Add `tests/fixtures/verification/scenarios/accepted-socket-restart-active-service.yaml` (`source: accepted`, `regression_detection`). Steps: init `listen-v1`, apply, assert `frontend.service` and `frontend.socket` are active, init `listen-v2` with `force: true`, plan, apply. Assertions: the plan output contains `service frontend.service will be stopped for the socket change and started again`, the second apply exits 0 with `Outcome: converged`, `ss -ltn` shows `127.0.0.1:18081` and not `:18080`, and `systemctl is-active frontend.service` succeeds. Verify with a passing `core-ops-verify run --scenario <file>` on the VM path, which also loads and validates the scenario.
- [x] 6.3 Add `tests/fixtures/verification/scenarios/accepted-socket-restart-inactive-service.yaml`. It has the same steps, plus `systemctl stop frontend.service` and a check that the service is inactive and the socket active before the second apply. Assertions: the second apply exits 0 with `Outcome: converged`, the new listener is active, and `frontend.service` is still `inactive` right after apply. Verify with a passing `core-ops-verify run --scenario <file>` on the VM path.

- [x] 6.4 Add `tests/fixtures/verification/scenarios/accepted-socket-added-running-service.yaml` (`source: accepted`, `regression_detection`) with a fixture revision `nosocket-v1` in `socket-restart-history/`: `listen-v1` without `frontend.socket` and without the socket references (`After=`, `Wants=`, `Sockets=`) in `frontend.container`, so `frontend.service` runs as a plain container. Steps: init `nosocket-v1`, apply, assert `frontend.service` active, init `listen-v1` with `force: true`, plan, apply. Assertions: the plan output contains `service frontend.service will be stopped for the socket change and started again`, the second apply exits 0 with `Outcome: converged`, `frontend.socket` and `frontend.service` are active, and `ss -ltn` shows `:18080`. Verify with a passing `core-ops-verify run --scenario <file>` on the VM path.

## 7. Gates

- [x] 7.1 Run `cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release` and verify it succeeds.
- [x] 7.2 Run `cargo test` and verify it passes.
- [x] 7.3 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [x] 7.4 Run `nix develop -c openspec validate socket-restart-sequence --strict` and verify it reports the change as valid.

## Workflow follow-up

- In the PR, archive the change with `openspec archive socket-restart-sequence`.
- Then run `cargo run --bin core-ops-release -- prepare --base-ref origin/master`, followed by `cargo run --bin core-ops-release -- validate --base-ref origin/master`. Confirm a minor bump and the proposal's Note in CHANGELOG.
- Record in `docs/follow-ups.md` as separate candidates: design Follow-ups (a) activation race, (b) `Service=` retarget, and removed socket drop-ins (design D7).
