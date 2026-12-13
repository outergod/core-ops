# Tasks

## 1. Unit

- [x] 1.1 Change `ExecStart=` in `systemd/core-ops.service` to `/usr/local/bin/core-ops agent`. Verify with `grep -n ExecStart systemd/core-ops.service` and `systemd-analyze verify systemd/core-ops.service` (no errors about the unit itself).
- [x] 1.2 In `tests/integration/test_systemd_units.rs`, assert the exact `ExecStart=/usr/local/bin/core-ops agent` line, and add a test that extracts the target of `install -m 0755 core-ops-linux-<arch> ...` from `README.md` and asserts the unit's `ExecStart=` starts with it (design D2). Verify the test fails against the old unit and passes against the new one.

## 2. VM scenario

- [x] 2.1 Copy the repository's `systemd/` directory into the guest run directory in the VM harness (`prepare_runtime_bindings`, design D3).
- [x] 2.2 Add the history fixture `tests/fixtures/verification/repos/agent-unit-history/` (`agent-v1`, `agent-v2`) and the accepted regression scenario `accepted-shipped-agent-unit.yaml`, which installs the binary and the shipped unit at the README locations and starts `core-ops.service` for each revision.
- [x] 2.3 Run the scenario on a live VM: it passes with the fixed unit and fails with the old `/usr/bin/core-ops` unit.

## 3. Gates

- [x] 3.1 Run `cargo test` and verify it passes.
- [x] 3.2 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [x] 3.3 Run `nix develop -c openspec validate agent-unit-local-bin --strict` and verify the change is valid.

## Workflow follow-up

- Run `openspec archive agent-unit-local-bin` in the PR, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`.
