# Tasks

VM scenario exemption: this change documents existing behavior and changes no host-visible behavior, so no new accepted scenario under `tests/fixtures/verification/scenarios/` is required. No code changes, so `cargo test` and `cargo clippy --all-targets -- -D warnings` are unaffected gates.

## 1. Baseline review

- [x] 1.1 Review the `mount-management` rows (from `001-gitops-quadlet-controller` and `005-native-mount-management`) in specs/LEDGER.md against specs/mount-management/spec.md; verify every mapped target names an existing requirement title and every reroute/superseded target exists
- [x] 1.2 Run `nix develop -c openspec validate baseline-mount-management --strict` and verify it reports the change as valid

## 2. Archive and release check

- [ ] 2.1 Run `openspec archive baseline-mount-management` in the PR, then verify `core-ops-release prepare --base-ref origin/master` reports no release and `core-ops-release validate --base-ref origin/master` passes
