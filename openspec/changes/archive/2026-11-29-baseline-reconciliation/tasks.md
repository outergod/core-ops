# Tasks

VM scenario exemption: this change only documents existing behavior and changes nothing visible on a host (see design.md, Constitution Check). The existing `tests/fixtures/verification/scenarios/accepted-config-change-restart.yaml` still covers the config-restart path.

## 1. Baseline review

- [x] 1.1 Review the `reconciliation` rows in `specs/LEDGER.md` for features 006-deterministic-reconcile and 014-config-restart-fidelity, and the IDs rerouted from 001, 002, 003, 007, 015 and 016 (see design.md Context). Verify that every FR/SC ID appears exactly once, that each `mapped` target matches a `### Requirement:` title in `specs/reconciliation/spec.md`, and that each `unbuilt` or `reroute` note agrees with design.md.
- [x] 1.2 Run `nix develop -c openspec validate baseline-reconciliation --strict` and verify that it reports the change as valid. Because the change touches no code, `cargo test` and `cargo clippy --all-targets -- -D warnings` must stay green with no new failures.
- [x] 1.3 Archive the change in the PR with `nix develop -c openspec archive baseline-reconciliation`. Then verify that `cargo run --bin core-ops-release -- prepare --base-ref origin/master` reports no release and that `cargo run --bin core-ops-release -- validate --base-ref origin/master` passes.
