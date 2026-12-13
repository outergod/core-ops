# Tasks

## 1. Rendering

- [x] 1.1 Change `apply_service_mount_dependencies` in `src/core/unit.rs` to render a single `[Unit]` section with `RequiresMountsFor=`, `After=` and `Requires=`, and no `[Service]` (design D1). Add unit tests in the same module for: all three directives present, only `RequiresMountsFor=`, only `After=`/`Requires=`, and no dependencies (no section header). Verify the rendered text never contains `[Service]`.
- [x] 1.2 Update the expected rendered contents in `tests/integration/test_mount_reuse.rs` and `tests/integration/test_mount_contracts.rs` to the new block. Keep input fixtures that author `[Service]\nRequiresMountsFor=` as they are, and add an assertion that such input still yields the same mount reference (design D3). Verify both test files pass.
- [x] 1.3 Add a planner test that a consumer deployed with the old `[Service]` block is classified `update` with a semantic diff limited to the generated block, and that a second plan after applying it is no-op (design D2). Verify with `cargo test`.

## 2. Documentation

- [x] 2.1 Move `RequiresMountsFor=` under `[Unit]` in the consumer example of `docs/development.md` ("Native Mount Management Workflow"). Verify with `grep -n -B3 RequiresMountsFor docs/development.md` that no example places it under `[Service]`.

## 3. VM scenario

- [x] 3.1 Extend `tests/fixtures/verification/scenarios/accepted-mount-convergence-reboot.yaml` with a step `sudo systemctl show -p RequiresMountsFor immich.service` asserting `step_stdout_contains` `/var/lib/immich/media`, and a step `! sudo journalctl -b --no-pager | grep -q "Unknown key 'RequiresMountsFor'"` asserting exit code `0`. Before relying on the first assertion, confirm the fixture's `immich.container` does not already get that path from a bind `Volume=` (Quadlet would add it itself); if it does, keep only the journal assertion. Verify with a passing `core-ops-verify run --scenario tests/fixtures/verification/scenarios/accepted-mount-convergence-reboot.yaml` on the verification host, and that the journal assertion fails against core-ops 4.1.0.

## 4. Gates

- [x] 4.1 Run `cargo test` and verify it passes.
- [x] 4.2 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [x] 4.3 Run `nix develop -c openspec validate mount-dependencies-in-unit-section --strict` and verify the change is valid.

## Workflow follow-up

- Run `openspec archive mount-dependencies-in-unit-section` in the PR, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`.
