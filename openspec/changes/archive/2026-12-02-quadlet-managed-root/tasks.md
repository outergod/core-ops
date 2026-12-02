# Tasks

Prerequisite: `quadlet-dir-quadlet-kinds-only` is implemented and archived first. Its "Quadlet directory ownership" text is already folded into this change's delta.

## 1. Managed root location

- [x] 1.1 Change the default of `--quadlet-dir` for `plan`, `apply` and `explain` (`src/cli/args.rs`) and the agent's fallback (`src/main.rs`) to `/etc/containers/systemd/core-ops`, and update the remaining hard-coded defaults in `src/io/apply.rs`, `src/core/verification_model.rs` and `src/cli/verification.rs` (design D1). Verify with argument-parsing tests and the host-agent "Defaults" scenario.
- [x] 1.2 Treat a missing Quadlet directory as empty in observation, create it on the first write, and fail with `missing quadlet dir: <parent>` only when its parent is missing (quadlet-artifacts "Missing Quadlet directory fails"). Verify with integration tests for its three scenarios, including that `plan` leaves the directory absent.

## 2. Interference scan

- [x] 2.1 Add a read-only scan in `src/io/observed.rs` over the roots of quadlet-artifacts "Quadlet interference scan" (design D2). It records shadowing files and foreign drop-in directories for desired Quadlet artifacts, skipping the Quadlet directory, dot-directories and `users/`. Verify with tests over temporary directory trees: a top-level file, a file in another subdirectory, a drop-in directory, a `users/` entry that is skipped, and the hermetic-scan scenario.
- [x] 2.2 Classify shadowed artifacts `blocked` and attach foreign drop-in notes (quadlet-artifacts "Shadowed artifacts are blocked", "Foreign drop-ins are reported"). Verify with `tests/integration/test_plan.rs` cases for their scenarios, in human and JSON output.

## 3. Adoption and leftovers

- [x] 3.1 Add `--adopt` to `plan` and `apply` (not `agent`), and decide adoptability from the file's location, the last-applied baseline and the flag (design D3). Verify with planner tests: adoptable through the baseline, adoptable through the flag, never adoptable outside the top level, and stateless `--source-repo` needing the flag.
- [x] 3.2 Plan adoption as write into the Quadlet directory, delete of the shadowing file and a reload. Classify it `update` with reason `adopted from <path>`, with no restart for equal contents and the change lifecycle otherwise (quadlet-artifacts "Adoption of top-level files"). Verify with apply-stub tests for both scenarios, checking the call log (no `restart alpha.service` for equal contents) and the files on disk.
- [x] 3.3 Plan leftovers recorded in the baseline for removal with reason `left by an earlier core-ops release`, and leave unrecorded top-level files untouched (quadlet-artifacts "Leftovers of earlier releases", reconciliation "Managed ownership scope"). Verify with tests for the leftover scenario and the "Foreign container next to the Quadlet directory" scenario.

## 4. Documentation

- [x] 4.1 Update `skill/core-ops-source-repo/SKILL.md`, `README.md`, `docs/development.md` and `systemd/core-ops.service` (if it names the directory) for the managed root, `--adopt`, shadowing and foreign drop-ins. Add the upgrade notes from the design's migration plan, including the binary rollback limitation. Verify that the skill-install and distribution-materials tests pass.
- [x] 4.2 Update test fixtures and scenario files that assert paths under `/etc/containers/systemd/` (`tests/fixtures/verification/scenarios/*.yaml`, `tests/unit/test_agent_state.rs`, `tests/unit/test_verification_execution.rs`, `tests/unit/test_rollback_detached.rs`, `tests/integration/test_migrate_legacy.rs`) to the managed root where they mean core-ops's files. Verify with `cargo test`.

## 5. VM scenarios

- [x] 5.1 Add `tests/fixtures/verification/scenarios/accepted-quadlet-managed-root-upgrade.yaml` (`source: accepted`, classes `regression_detection` and `upgrade_transition`). Steps: install 4.1.0 and apply a fixture with `alpha.container`, upgrade the binary, apply again. Assert:
  - `/etc/containers/systemd/core-ops/alpha.container` exists and the top-level file is gone;
  - the `alpha.service` main PID is unchanged across the upgrade apply;
  - a second apply plans no change.

  Verify with a passing `core-ops-verify run --scenario <file>` on the verification host.
- [x] 5.2 Add `tests/fixtures/verification/scenarios/accepted-quadlet-foreign-units.yaml` (`source: accepted`). Steps: place a foreign `guest.container` and a foreign `alpha.container` at the top level, then apply a fixture desiring `alpha.container` without and then with `--adopt`. Assert:
  - `guest.service` keeps running throughout;
  - the first apply reports `alpha.container` blocked with `rerun with --adopt`;
  - the second apply adopts it;
  - `quadlet -dryrun` on the guest shows `SourcePath=/etc/containers/systemd/core-ops/alpha.container`, guarding the generator behavior this design relies on.

  Verify with a passing scenario run.
- [x] 5.3 Let scenarios express both runs: `adopt: true` on `plan`/`apply` actions renders `--adopt`, and `expected_exit_behavior: failure` makes a step pass on a non-zero exit (verification-harness delta). Verify with rendering, validation and execution tests.

## 6. Gates

- [x] 6.1 Run `cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release` and verify it succeeds.
- [x] 6.2 Run `cargo test` and verify it passes.
- [x] 6.3 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [x] 6.4 Run `nix develop -c openspec validate quadlet-managed-root --strict` and verify the change is valid.

## Workflow follow-up

- Run `openspec archive quadlet-managed-root` in the PR, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`, and verify that the version bump is major.
