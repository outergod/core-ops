# Tasks

## 1. Restart rule

- [x] 1.1 In `src/core/planner.rs`, make `restart_trigger_dependency` skip dependencies whose desired object has quadlet type `socket` (not every id ending in `.socket`: a managed config path may too), leaving the dependency graph and `dependency_context` unchanged (design D1, D2). Verify with `tests/unit/test_planner.rs` deterministic-plan cases for every scenario of quadlet-artifacts "Socket changes restart no dependents": a changed socket with an unchanged `Sockets=`/`After=` consumer gives `no_op`, a newly added socket with an unchanged `Wants=` consumer gives `no_op`, and a changed socket plus a changed consumed config gives `restart` with reason `restart required because /etc/app/env changed`; a changed managed config `/etc/app/listener.socket` still restarts its consumer. Verify that the existing deterministic planner tests pass unchanged.

## 2. Plan and apply output

- [x] 2.1 Add `tests/integration/test_plan.rs` cases (stateless `plan` with in-memory state): `app.socket` changes, the unchanged `app.container` names it in `Sockets=` and `After=`, and `app.service` is active, then inactive. Verify in both cases that the `app.container` entry has action `no_op`, `summary.changed_count` is 1, human output has no `[↻]` line, and in the active case the `app.socket` entry still carries `activated_service`.
- [x] 2.2 Extend the live-apply test in `tests/integration/test_unit_lifecycle.rs` with an unchanged socket-activated `traefik.container` in the source repository and on the host. Verify that apply exits successfully, the JSON report's summary counts one update and no restart, no event names `traefik.container` with state `restarted`, and the systemctl call order (`stop traefik.service`, `restart traefik.socket`, `start traefik.service`) is unchanged.

## 3. Accepted VM scenarios

- [x] 3.1 In `tests/fixtures/verification/scenarios/accepted-socket-restart-active-service.yaml`, add `step_stdout_contains` assertions with `expected_state: "\n1 update • 1 unchanged\n"` on `plan-listen-v2` and `apply-listen-v2`, which fail when the summary reads `1 update • 1 restart` (the harness has no negative stdout assertion, and the unchanged `frontend.container` is counted). In `accepted-socket-restart-inactive-service.yaml`, add a `plan-listen-v2` step before `apply-listen-v2` and the same two assertions. Verify both with a passing `core-ops-verify run --scenario <file>` on ulthar (`CORE_OPS_VERIFY_VM_HOST=ulthar CORE_OPS_VERIFY_CORE_OPS_BIN=target/debug/core-ops`).
- [x] 3.2 Verify that each new assertion fails against the 3.2.0 behavior by running the active-service scenario with a `core-ops` binary built from `socket-restart-sequence` (before 1.1), and record the failing assertion in the PR description.

## 4. Gates

- [x] 4.1 Run `cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release` and verify it succeeds.
- [x] 4.2 Run `cargo test` and verify it passes.
- [x] 4.3 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [x] 4.4 Run `nix develop -c openspec validate socket-phantom-restart --strict` and verify it reports the change as valid.

## Workflow follow-up

- This branch stacks on `socket-restart-sequence` (PR #53). Rebase onto master after #53 merges, before opening this PR for merge.
- Remove the "A socket change classifies its socket-activated container as `restart`" entry from `docs/follow-ups.md`.
- In the PR, archive with `openspec archive socket-phantom-restart`, then run `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`. Confirm a patch bump to 3.2.1 and the proposal's Note in CHANGELOG.
