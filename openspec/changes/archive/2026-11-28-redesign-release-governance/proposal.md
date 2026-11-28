## Why

Release governance guesses the required SemVer bump from file paths, and the guess is wrong in both directions:

- **Too strict.** Tooling and planning files such as `.specify/` scripts or OpenSpec's `.openspec.yaml` fall through to a default rule that treats them as releasable. Adding one demands a minor bump; deleting or renaming one demands a major bump. Under that rule every OpenSpec change would need at least a minor release, and archiving one in a later PR would need a major release.
- **Too loose.** `specs/016-source-repository-layout/skill/SKILL.md` is compiled into the binary via `include_bytes!` but is exempt, because it is Markdown under `specs/`. A CLI flag removed inside an existing file is only classified `patch`.

Release intent is also declared twice per PR (fragment intent and the Cargo.toml version bump). After merge, a bot push rewrites CHANGELOG and deletes fragments. That push needs a GitHub App installation, a ruleset bypass, and two repository secrets.

The project is adopting OpenSpec, so this is the moment to make each OpenSpec change the unit of release intent and remove the friction before it is in daily use.

## What Changes

- Each OpenSpec change declares its release intent in a `## Release` section of its `proposal.md`: `Intent: none | patch | minor | major` plus a one-line `Note` for the changelog.
- Changes that do not alter spec-level behavior are expressed as **proposal-only** changes using OpenSpec's native `skip_specs: true`. The `changes/<id>.md` fragment mechanism is removed. **BREAKING** (contributor workflow and fragment format).
- An explicit **shipped-inputs** allowlist replaces path-based bump inference. A change set that touches a shipped input must archive at least one OpenSpec change with intent of `patch` or higher. Every other path is exempt.
- The required version is **derived, not guessed**: `Cargo.toml` at HEAD must equal the version at `--base-ref` bumped by the highest intent among changes archived in `base..HEAD`. An exact match is required, not "at least".
- The PR does all release bookkeeping. A new `core-ops-release prepare` writes the `Cargo.toml` version and the `## [x.y.z]` CHANGELOG section from the archived changes. `validate` checks that they match.
- The post-merge `promote` step is removed, along with the bot push and its prerequisites (GitHub App token minting, ruleset bypass actor, `APP_ID`, `APP_PRIVATE_KEY`). CI on master only creates the GitHub Release and tag when `v<Cargo.toml>` does not exist yet. **BREAKING** (`core-ops-release promote` and `changelog` subcommands removed).
- Release cadence is unchanged: every merge to master that bumps `Cargo.toml` is a release.
- `openspec/config.yaml` lands with this change. It carries the project context and the proposal rule that makes authors and agents write the `## Release` section.

## Capabilities

### New Capabilities

- `release-governance`: how a change set declares release intent through OpenSpec changes, which paths count as shipped inputs, how the required version and CHANGELOG section are derived and validated, and how CI publishes a release on master.

### Modified Capabilities

(none; no OpenSpec capability baseline exists yet. The previous behavior is documented in `specs/011-semver-changelog-governance/` and `specs/012-unify-ci-release/`, which remain as frozen history.)

## Impact

- **Code**: `src/core/release_governance.rs`, `src/io/release_governance.rs`, `src/bin/core-ops-release.rs`. Path classification, fragment parsing and promote are replaced by shipped-input detection, proposal parsing and `prepare`.
- **Tests**: `tests/integration/test_release_governance_*.rs` and `release_governance_support.rs` are rewritten for the new model.
- **CI**: `.github/workflows/ci.yml`. The release job loses the App token, the promote step and the push loop. The `ci` job's `validate` step keeps its `--base-ref HEAD^` shape.
- **Repository settings** (manual, after merge): remove the `core-ops-release` App bypass from the master ruleset and delete `APP_ID` / `APP_PRIVATE_KEY`. Uninstall the App if nothing else uses it.
- **Docs**: `CLAUDE.md` and `AGENTS.md` release sections, `changes/README.md` (removed), `docs/development.md`. The CHANGELOG managed-block markers and the `[Unreleased]` heading are retired.
- **Contributors**: release intent moves from `changes/<id>.md` to the OpenSpec proposal, and the PR author runs `core-ops-release prepare` before merge.

## Release

- Intent: major
- Note: Release governance now derives release intent from OpenSpec changes. The `changes/` fragments, `core-ops-release promote` and `core-ops-release changelog` are removed; `core-ops-release prepare` writes the version bump and CHANGELOG section in the PR, and CI only tags and publishes.
