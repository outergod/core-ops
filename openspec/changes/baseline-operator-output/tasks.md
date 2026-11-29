# Tasks

## 1. Baseline review

- [x] 1.1 Review the `operator-output` rows in `specs/LEDGER.md` (feature 007-explainable-reconcile-interface, plus the rows rerouted from features 001, 006, 010 and 014). Check that every `mapped` target names a requirement title that exists in `specs/operator-output/spec.md`, that every evidence reference resolves to a real test or item, and that the reroutes to `reconciliation` appear in that capability's rows.
- [x] 1.2 Run `nix develop -c openspec validate baseline-operator-output --strict` and confirm it reports the change as valid.
- [ ] 1.3 Archive in the PR with `nix develop -c openspec archive baseline-operator-output`. Then confirm that `cargo run --bin core-ops-release -- prepare --base-ref origin/master` reports no release and that `cargo run --bin core-ops-release -- validate --base-ref origin/master` passes. No code changes, so the `cargo test` and `cargo clippy --all-targets -- -D warnings` gates are unaffected. VM-scenario exemption: no host-visible behavior changes (see design.md, Constitution Check).
