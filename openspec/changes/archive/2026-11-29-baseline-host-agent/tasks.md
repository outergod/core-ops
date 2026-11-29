# Tasks

VM scenario exemption: this change documents existing behavior and changes no host-visible behavior, so no new accepted scenario under `tests/fixtures/verification/scenarios/` is required. No code changes, so `cargo test` and `cargo clippy --all-targets -- -D warnings` are unaffected gates.

## 1. Baseline review

- [x] 1.1 Review the `host-agent` rows (`002-systemd-agent` plus `001-gitops-quadlet-controller` FR-005) in specs/LEDGER.md against specs/host-agent/spec.md; verify every mapped target names an existing requirement title and every reroute/superseded target exists
- [x] 1.2 Run `nix develop -c openspec validate baseline-host-agent --strict` and verify it reports the change as valid

## 2. Archive and release check

- [ ] 2.1 Run `openspec archive baseline-host-agent` in the PR, then verify `core-ops-release prepare --base-ref origin/master` reports no release and `core-ops-release validate --base-ref origin/master` passes
