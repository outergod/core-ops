# Tasks

## 1. Baseline review

- [x] 1.1 Review the `source-layout` rows in `specs/LEDGER.md` (features 003-layered-overrides, 016-source-repository-layout, 017-real-world-validation). Done when every mapped row's target matches a requirement title in `specs/source-layout/spec.md` and every reroute names an existing capability.
- [x] 1.2 Run `nix develop -c openspec validate baseline-source-layout --strict`. Done when it reports the change as valid.
- [ ] 1.3 Archive the change in the PR with `openspec archive baseline-source-layout`. Done when `core-ops-release prepare --base-ref origin/master` reports no release and `core-ops-release validate --base-ref origin/master` passes.

Exemptions: no VM-backed scenario (no host-visible behavior changes; see design.md Constitution Check). No code changes, so the `cargo test` and `cargo clippy --all-targets -- -D warnings` gates are unaffected and run in CI as usual.
