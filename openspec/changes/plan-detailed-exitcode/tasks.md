# Tasks

## 1. CLI

- [ ] 1.1 Add `--detailed-exitcode` to `PlanArgs` in `src/cli/args.rs`, with help text naming statuses 0 and 3. Verify with an argument-parsing test and that `core-ops plan --help` lists the flag.
- [ ] 1.2 In `src/cli/plan.rs` and `src/main.rs`, exit 3 after printing when the flag is set and the summary has `changed_count + blocked_count > 0` (design D1, D2). Verify with CLI tests in `tests/integration/test_plan.rs` for every scenario of operator-output "Plan exit status", in human and `--json` modes and in stateless mode.
- [ ] 1.3 Document the flag in `skill/core-ops-source-repo/SKILL.md` and `README.md` as the check for a host that core-ops takes over. Verify that the skill-install and distribution-materials tests still pass.

## 2. VM scenario

- [ ] 2.1 Record an exemption: no new VM scenario. The change maps an existing plan summary to an exit status and has no host-visible effect beyond the process status, which integration tests cover.

## 3. Gates

- [ ] 3.1 Run `cargo test` and verify it passes.
- [ ] 3.2 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [ ] 3.3 Run `nix develop -c openspec validate plan-detailed-exitcode --strict` and verify the change is valid.

## Workflow follow-up

- Run `openspec archive plan-detailed-exitcode` in the PR, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`.
