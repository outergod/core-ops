# Tasks

## 1. Baseline review

- [x] 1.1 Review the `distribution` rows in `specs/LEDGER.md` (010-distribution-readiness, 011-semver-changelog-governance, 012-unify-ci-release). Done when every FR/SC ID has exactly one row and every `mapped` target matches a requirement title in `specs/distribution/spec.md`, `specs/release-governance/spec.md` (this change's delta) or `openspec/specs/release-governance/spec.md`.
- [x] 1.2 Run `nix develop -c openspec validate baseline-distribution --strict`. Done when it reports the change as valid. No source changes, so `cargo test` and `cargo clippy --all-targets -- -D warnings` stay green as they are. VM-scenario exemption: this change documents existing behavior, and no host-visible behavior changes.
- [ ] 1.3 Archive the change in the PR (`nix develop -c openspec archive baseline-distribution`). Done when `cargo run --bin core-ops-release -- prepare --base-ref origin/master` reports that no release is required and `cargo run --bin core-ops-release -- validate --base-ref origin/master` passes.
