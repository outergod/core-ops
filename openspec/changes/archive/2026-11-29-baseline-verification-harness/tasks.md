# Tasks

## 1. Baseline review

- [x] 1.1 Review this capability's rows (features 008-e2e-verification-harness and 009-serial-console-readiness) in specs/LEDGER.md against `specs/verification-harness/spec.md` and design.md decisions D1-D21
- [x] 1.2 Run `nix develop -c openspec validate baseline-verification-harness --strict` (VM-scenario, `cargo test` and clippy gates exempt: documentation only, no host-visible or code changes)

## 2. Archive and release check

- [ ] 2.1 Archive in the PR with `openspec archive baseline-verification-harness`, then confirm `core-ops-release prepare --base-ref origin/master` reports no release and `core-ops-release validate --base-ref origin/master` passes
