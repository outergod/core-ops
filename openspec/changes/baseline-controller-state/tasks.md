# Tasks

VM scenario exemption: this change only documents existing behavior, so no host-visible behavior changes and no scenario under `tests/fixtures/verification/scenarios/` is needed (constitution §10). It touches no Rust source, so the `cargo test` and `cargo clippy --all-targets -- -D warnings` gates are run as regression checks only.

## 1. Baseline review

- [x] 1.1 Review the `controller-state` rows in `specs/LEDGER.md` (Spec Kit features `004-reconcile-provenance` and `015-controller-state-lifecycle`) against `specs/controller-state/spec.md` and the divergences in `design.md`. Verify that every FR/SC ID has exactly one row, and that every `mapped` target names a requirement title that exists in the spec.
- [x] 1.2 Run `nix develop -c openspec validate baseline-controller-state --strict` and verify that it reports the change as valid. Then verify that `cargo test` and `cargo clippy --all-targets -- -D warnings` still pass.
- [ ] 1.3 Archive the change in the PR (`nix develop -c openspec archive baseline-controller-state`). Then verify that `cargo run --bin core-ops-release -- prepare --base-ref origin/master` reports that no release is required, and that `cargo run --bin core-ops-release -- validate --base-ref origin/master` passes with `Cargo.toml` unchanged.
