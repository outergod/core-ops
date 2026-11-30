## 1. Preconditions

- [x] 1.1 On the verification VM (ulthar), confirm that Podman's quadlet generator accepts a `.container` with an `[X-CoreOps]` section holding `Activation=on-demand`. Run `/usr/lib/systemd/system-generators/podman-system-generator --dryrun` against a test file and check that the generated service loads (`systemctl show -p LoadState` is `loaded`). If the generator rejects the section, stop and revise design D1 before writing code.

## 2. Recognition and validation

- [x] 2.1 Add the pure resolver `on_demand_units` in `src/core/verify.rs` (design D1, D2). Its input is the unit name, quadlet type and contents of each desired unit. It returns the runtime unit names of desired `.container` units that are on-demand, through the marker or the section-aware `Unit=` of a non-template `.timer` or `.path`. Verify with `tests/unit/test_verification.rs` cases for every scenario of unit-activation "On-demand unit recognition", plus `Unit=` outside `[Timer]`, a commented-out `Unit=`, and two assignments where the last one wins.
- [x] 2.2 Validate `Activation=` in `src/core/evaluate.rs` (design D7, unit-activation "Activation marker validation"). Verify with evaluation tests for both scenarios, plus a template container with the marker that loads, and an unrelated `[X-CoreOps]` key in a container that still loads.

## 3. Observation and health

- [x] 3.1 Query `LoadState,Result` in `query_unit_state` (`src/io/observed.rs`), and add `load_state` and `result` (`Option<String>`) to `ObservedUnit` in `src/core/types.rs`. Update the existing literals (design D5). Verify with a `tests/integration/test_socket_dropins.rs`-style `systemctl` stub test that the parsed fields match the stub output, and that `cargo test` still passes.
- [x] 3.2 In `verify_state`, verify on-demand units by `LoadState` and `Result` (unit-activation "On-demand unit health"). Verify with `tests/unit/test_verification.rs` cases for these states:
  - `inactive` with `success`: passes.
  - `activating` with `success`: passes.
  - `failed` with `exit-code`: fails with `last run failed: exit-code`.
  - `not-found`: fails with `unit not found`.
  - An ordinary container that is `inactive` with `success`: still fails with `unit not active: Inactive`.
- [x] 3.3 Exclude on-demand units in `workload_supports_runtime_recovery` (`src/core/reconcile.rs`, design D4). Verify with a `reconcile_apply` test with stubbed dependencies: a failed on-demand unit gets no `StartUnit`, and the run status is failure with `last run failed: exit-code`.

## 4. Planning

- [x] 4.1 Extend the activation guard in `plan_with_instance_restarts` (design D3). Drop `StartUnit` and `RestartUnit` whose runtime target is on-demand unless they carry `SOCKET_SERVICE_PRECONDITION`. Verify with `tests/unit/test_planner.rs` cases for every scenario of unit-activation "On-demand activation guard", and for a socket created next to an inactive on-demand same-stem container (no start of its service).
- [x] 4.2 In `plan_deterministic_reconciliation_with_runtime`, compute the on-demand set from the desired snapshot. Skip on-demand objects in both restart passes, classify a failed on-demand object `no_op` with reason `on-demand unit's last run failed: <result>`, and add its drift record with `auto_action: false` and `attention_required: true` (design D6). Verify with `tests/unit/test_planner.rs` cases for every scenario of reconciliation "On-demand units get no restart classification" and "Failed on-demand unit drift record".
- [x] 4.3 In `src/cli/report.rs`, print `last run failed: <result>; on-demand units are not started by core-ops` beneath a failed on-demand `no_op` entry. Verify with `tests/integration/test_plan.rs` cases for operator-output "Plan line for a failed on-demand unit", and for the JSON entry (`no_op`, one `runtime_variance` cause, summary counts unchanged).
- [x] 4.4 Verify the apply path in `tests/integration/test_unit_lifecycle.rs` with a call-logging `systemctl` stub. Adding `site-fetch.container` and `site-fetch.timer` must log `start site-fetch.timer` and no `start site-fetch.service`, and a second apply with the stub reporting `inactive`/`success` must log no start and exit 0.

## 5. Documentation and VM scenario

- [x] 5.1 Document on-demand activation in `skill/core-ops-source-repo/SKILL.md`: the marker, the timer and path rule, and that a failed last run blocks convergence until a later run succeeds or someone runs `systemctl reset-failed`.
- [x] 5.2 Add the fixture `tests/fixtures/verification/repos/on-demand-history/` in the layered format, with `pipeline-v1` and `pipeline-v2`.
  - Common to both revisions, service `pipeline`:
    - `quadlet/site-fetch.container`: `Type=oneshot`. It appends `fetch` to `/var/tmp/on-demand/runs` through a bind mount.
    - `systemd/site-fetch.timer`: `OnActiveSec=1d`, `Unit=site-fetch.service`, `[Install] WantedBy=timers.target`.
    - `quadlet/site-deploy.container`: `Type=oneshot` with `[X-CoreOps] Activation=on-demand`. It appends `deploy` to the same file, and exits 1 while `/var/tmp/on-demand/fail` exists.
  - `pipeline-v2` changes only an `Environment=` line in `site-deploy.container`.
  - Verify that `core-ops plan --source-repo <revision dir> --host test-vm` renders each revision.
- [x] 5.3 Add `tests/fixtures/verification/scenarios/accepted-on-demand-activation.yaml` (`source: accepted`, classes `convergence` and `idempotency`).
  - Steps:
    1. Init `pipeline-v1`, apply, apply again.
    2. Start `site-fetch.service` by hand, then apply.
    3. Create the fail flag and run `! systemctl start site-deploy.service`, then plan and apply.
    4. Remove the flag, `systemctl reset-failed site-deploy.service`, init `pipeline-v2` with `force: true`, and apply.
  - Assertions:
    - Both first applies report `Outcome: converged`, `site-fetch.timer` is active, and the runs file does not exist.
    - After the manual fetch, apply reports converged and the runs file holds exactly one `fetch`.
    - The plan with the failed deploy contains `last run failed: exit-code`, its apply exits 1, and the runs file still holds one `deploy` line.
    - The `pipeline-v2` apply reports converged, and the runs file still holds one `deploy` line.
  - Verify with a passing `core-ops-verify run --scenario <file>` on ulthar, and with a `core-ops` built from `master` before this change failing the first-apply assertions.

## 6. Gates

- [x] 6.1 Run `cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release` and verify it succeeds.
- [x] 6.2 Run `cargo test` and verify it passes.
- [x] 6.3 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [x] 6.4 Run `nix develop -c openspec validate on-demand-activation --strict` and verify it reports the change as valid.

## Workflow follow-up

- [x] 7.1 Run `openspec archive on-demand-activation`, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`, and verify that the version becomes 3.3.0.
