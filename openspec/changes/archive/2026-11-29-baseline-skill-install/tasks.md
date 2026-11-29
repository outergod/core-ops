# Tasks

## 1. Baseline review

- [x] 1.1 Review the `skill-install` rows in `specs/LEDGER.md` (016-source-repository-layout FR-019 to FR-022, SC-002, SC-006). Done when every mapped row's target matches a requirement title in `specs/skill-install/spec.md`.
- [x] 1.2 Run `nix develop -c openspec validate baseline-skill-install --strict`. Done when it reports the change as valid.
- [x] 1.3 Archive the change in the PR with `openspec archive baseline-skill-install`. Done when `core-ops-release prepare --base-ref origin/master` reports no release and `core-ops-release validate --base-ref origin/master` passes.

Exemptions: no VM-backed scenario (no host-visible behavior changes; see design.md Constitution Check). No code changes, so the `cargo test` and `cargo clippy --all-targets -- -D warnings` gates are unaffected and run in CI as usual.
