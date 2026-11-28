## 1. OpenSpec from the dev shell

- [x] 1.1 Add the `openspec` flake input pinned to `github:Fission-AI/OpenSpec/v2.2.0` (no `follows`), add its default package to the dev shell, and lock it (`nix flake lock`). Verify that `nix develop -c openspec --version` prints `2.2.0` and that `git diff flake.lock` adds only the openspec node and its inputs (design D1).
- [x] 1.2 On the maintainer machine, inside `nix develop`, run `openspec update` (choosing global) or `openspec init --tools claude,codex` to migrate the untracked 1.x skill and command copies to global skills. Verify that `/openspec-propose` and `/openspec` are available in a new Claude Code session, that `.claude/commands/opsx/` and `.claude/skills/openspec-*` are gone from the repository directory, and that `git status` shows no change to `openspec/config.yaml` (design D2).

## 2. release-governance spec for OpenSpec 2.x

- [x] 2.1 Check that release-governance tests cover the scenarios introduced by the delta (design D8): "Header edit" passes, "Release section without releasing intent" fails with `changelog_unexpected_section`, "Unlisted path" (`flake.nix`) is not shipped, and "Rebase-merged pull request" validates as one change set. Add any missing test. Verify with `cargo test release_governance`.

## 3. Constitution

- [x] 3.1 `git mv .specify/memory/constitution.md docs/constitution.md`, apply the D4 term mapping, replace the Sync Impact Report comment with an amendment note, and set the version to 1.6.1 with today's Last Amended date. Verify that `grep -nE 'plan|Spec Kit|\.specify' docs/constitution.md` has no Spec Kit artifact references left.

## 4. OpenSpec configuration

- [x] 4.1 Extend `openspec/config.yaml` with the D5 rules and point `context` at `docs/constitution.md` and the dev shell. Verify that `openspec instructions design --change adopt-openspec --json` shows the Constitution Check rule and that `openspec validate adopt-openspec --strict` passes.

## 5. Retire Spec Kit tooling

- [x] 5.1 Delete `.specify/` and the 14 tracked `.claude/skills/speckit-*` directories (`git rm -r`), and untrack `.claude/scheduled_tasks.lock` (`git rm --cached`). Verify that `git ls-files .specify .claude` prints nothing.

## 6. Agent instructions

- [x] 6.1 Rewrite `AGENTS.md` per D3: hand-written stack summary, corrected Project Structure, no Recent Changes or `MANUAL ADDITIONS` markers, Release Governance and Verification Harness Playbook kept, plus a short OpenSpec workflow pointer (dev shell, the `/openspec` router and `/openspec-*` skills, `specs/0NN-*` is frozen history). Verify that `grep -n 'Auto-generated\|MANUAL ADDITIONS\|changes/ ' AGENTS.md` prints nothing.
- [x] 6.2 Apply the D6 scope change to "Mandatory E2E Scenario Authoring" in `AGENTS.md`. Verify that the section names host-visible behavior and the exemption path, matching constitution §10.
- [x] 6.3 Replace `CLAUDE.md` with the single import line `@AGENTS.md`. Verify that a new Claude Code session in the repository lists AGENTS.md content among its loaded instructions.

## 7. Developer docs and contract test

- [x] 7.1 Rewrite the "Spec-Driven Development" section of `docs/development.md` for OpenSpec: the dev shell provides OpenSpec 2.2.0, the one-time global skill setup from 1.2, skill names (`/openspec-propose`, `/openspec-apply-change`, `/openspec-archive-change`, router `/openspec`), the change lifecycle (propose → apply → archive in the PR → `prepare`), and `specs/0NN-*` versus `openspec/specs/`. Keep the release-flow snippets the docs test requires.
- [x] 7.2 Update `tests/integration/test_release_governance_docs.rs` to check AGENTS.md and `docs/development.md` for the snippets and to assert that CLAUDE.md is exactly the `@AGENTS.md` import. Verify with `cargo test --test integration release_governance_docs` (or the suite's equivalent filter).

## 8. Close out

- [x] 8.1 Run `cargo test` and `cargo clippy --all-targets -- -D warnings` and verify both pass.
- [x] 8.2 Archive this change (`openspec archive adopt-openspec`, using the dev shell's OpenSpec) and verify that `openspec validate --all --strict` passes. Then verify that `cargo run --bin core-ops-release -- prepare --base-ref origin/master` reports that no release is required and that `validate --base-ref origin/master` passes with `Cargo.toml` unchanged.
- [ ] 8.3 After merge, confirm that the master CI run succeeded without publishing a release. That run is the evidence for `redesign-release-governance` task 7.3. Tick that task in `openspec/changes/archive/2026-11-28-redesign-release-governance/tasks.md` in the next PR, since the evidence only exists after this merge.
