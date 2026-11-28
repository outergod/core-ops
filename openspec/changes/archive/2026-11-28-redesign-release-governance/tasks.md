## 1. OpenSpec project configuration

- [x] 1.1 Write `openspec/config.yaml` with the project `context` (stack, binaries, principle summary, gates) and a `rules.proposal` entry requiring a `## Release` section with `- Intent: none|patch|minor|major` and a `- Note:` for releasing intents (design D10). Verify with `openspec instructions proposal --change redesign-release-governance --json`, which shows the context and rule.

## 2. Core model

- [x] 2.1 Replace path classification in `src/core/release_governance.rs` with a pure shipped-input classifier implementing the spec allowlist (including the explicit `specs/016-source-repository-layout/skill/SKILL.md` entry). Verify with unit tests: each allowlisted path is shipped, and `openspec/`, `.specify/`, `.claude/`, `docs/`, `specs/` (other files), `tests/` and `.github/` are not, for added, modified, deleted and renamed kinds.
- [x] 2.2 Add a test that scans `src/**/*.rs` for `include_bytes!`/`include_str!` targets and asserts each resolved path is classified shipped (design D3). Verify by temporarily pointing the allowlist entry elsewhere and seeing the test fail.
- [x] 2.3 Implement the pure `## Release` section parser (intent and note, with the errors from the spec: missing section, unknown intent, releasing intent without a note). Verify with unit tests covering every scenario of "Release intent is declared in the OpenSpec proposal".
- [x] 2.4 Implement required-version derivation (highest intent applied to the base version; `none` leaves it unchanged) and exact-match comparison. Verify with unit tests for the "Highest intent wins", over-bump, under-bump and "Version bump without releasing intent" scenarios.
- [x] 2.5 Implement CHANGELOG section rendering and comparison: insert above the newest release section, use `### Changed` with notes ordered by archive directory name, detect edits to historical sections, and replace stale new-relative-to-base sections. Verify with unit tests for the matching, missing/stale and history-rewritten scenarios.
- [x] 2.6 Assemble the pure evaluation: shipped inputs touched plus archived releasing changes plus versions plus CHANGELOG produce a result with all failures collected (no early return) and the legacy-fragment rule for added or modified `changes/*`. Verify with unit tests that report multiple failures in one run and reject `changes/fix-plan-output.md`.
- [x] 2.7 Remove the fragment model, the `scope`/`release_preparation` fields, the `release_metadata_version_sync` rule and promote logic from the core module (design D7). Verify with `cargo build` and no remaining references in `grep -rn 'release_preparation\|promote' src/`.

## 3. I/O boundary and CLI

- [x] 3.1 In `src/io/release_governance.rs`, collect `base..HEAD` name-status with rename detection, the proposals of changes added under `openspec/changes/archive/*/` (design D9), and the `Cargo.toml`/`Cargo.lock` versions at the base and HEAD. Verify with an integration test on a temporary git repository where a change is renamed into `archive/` in its own commit.
- [x] 3.2 Rework `validate` in `src/bin/core-ops-release.rs` onto the new evaluation, keeping `--repo-root`, `--base-ref`, `--head-ref` and `--json`, and emit JSON with touched shipped inputs, releasing changes and intents, base/required/actual versions, and failures. Verify with an integration test asserting the JSON fields.
- [x] 3.3 Add `prepare` (writes `Cargo.toml`, the `core-ops` entry in `Cargo.lock`, and the CHANGELOG section with the current UTC date; preserves the date of a matching existing section; no-op with a message when nothing releases). Verify with integration tests for "Preparing a release", "Idempotent re-run" and "Nothing to release", and check that `cargo build --locked` succeeds after `prepare`.
- [x] 3.4 Remove the `changelog` and `promote` subcommands. Verify that `core-ops-release promote` exits with clap's unknown-subcommand error.

## 4. Test suite migration

- [x] 4.1 Rewrite `tests/integration/release_governance_support.rs` and the `test_release_governance_{validation,semver,exemptions,changelog}.rs` suites around the spec scenarios. Delete tests that only covered fragments or promote. Verify with `cargo test release_governance`.
- [x] 4.2 Update `test_release_governance_workflow.rs` and `test_release_governance_docs.rs` to assert the new `ci.yml` shape and the new docs content. Verify with `cargo test release_governance`.

## 5. CI workflow

- [x] 5.1 In the `ci` job of `.github/workflows/ci.yml`, keep `validate --base-ref HEAD^` for pull requests and use `--base-ref ${{ github.event.before }}` on master pushes, ensuring the checkout depth reaches that commit. Verify with the updated workflow test.
- [x] 5.2 In the release job, remove the App token step, the token on checkout, the promote step and the push loop. Keep the draft-release guard, and publish with `gh release create` using notes extracted from the committed CHANGELOG section. Verify with the updated workflow test, and check that `grep -n 'create-github-app-token\|promote\|git push' .github/workflows/ci.yml` returns nothing.

## 6. Documentation

- [x] 6.1 Rewrite the Release Governance sections of `CLAUDE.md` and `AGENTS.md` for the new flow: Release section, proposal-only changes, `prepare`, shipped inputs, and no bot or App prerequisites. Delete `changes/README.md` and the `changes/` directory. Verify with `test_release_governance_docs.rs`.
- [x] 6.2 Update the release paragraphs of `docs/development.md` and remove the CHANGELOG `## [Unreleased]` block and the `core-ops-release:start/end` markers (design D8). Verify with `grep -rn 'core-ops-release:start\|changes/<' --include=*.md .`, which leaves only frozen history under `specs/` and released CHANGELOG sections.

## 7. Release this change

- [x] 7.1 Run `cargo test` and `cargo clippy --all-targets -- -D warnings` and verify both pass.
- [x] 7.2 Archive this change (`openspec archive redesign-release-governance`), run `core-ops-release prepare --base-ref <master>`, and verify that `Cargo.toml`/`Cargo.lock` declare `3.0.0`, that CHANGELOG has the `## [3.0.0]` section with this proposal's note, and that `core-ops-release validate --base-ref <master>` passes.
- [x] 7.3 After merge, confirm that `v3.0.0` was published by the new release job with no CI commit on master. Then remove the App bypass from the master ruleset and delete `APP_ID`/`APP_PRIVATE_KEY` (design Migration Plan step 3), and verify the next non-releasing merge succeeds without them.
