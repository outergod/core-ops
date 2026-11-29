# release-governance Specification

## Purpose
Release governance keeps master releasable. It derives every release (its SemVer version, its CHANGELOG entry and its publication) from the release intent declared by the OpenSpec changes in a change set, and it rejects change sets whose shipped artifacts change without declared intent.

## Requirements

### Requirement: Release intent is declared in the OpenSpec proposal
Every OpenSpec change SHALL declare its release intent in a `## Release` section of its `proposal.md`. The section SHALL contain an `Intent:` line whose value is exactly one of `none`, `patch`, `minor` or `major`. When the intent is `patch`, `minor` or `major`, the section SHALL also contain a non-empty single-line `Note:` that becomes the change's CHANGELOG entry. When the intent is `none`, the `Note:` line MAY be omitted.

#### Scenario: Well-formed release section
- **WHEN** an archived change's proposal contains `## Release` with `- Intent: minor` and `- Note: Add --source-repo to plan`
- **THEN** release governance reads the intent as `minor` and the CHANGELOG entry as `Add --source-repo to plan`

#### Scenario: Missing release section
- **WHEN** a change archived in the change set has a proposal without a `## Release` section
- **THEN** validation fails and names the change and the missing section

#### Scenario: Unknown intent value
- **WHEN** a proposal's release section declares `- Intent: breaking`
- **THEN** validation fails and lists the accepted values `none`, `patch`, `minor` and `major`

#### Scenario: Releasing intent without a note
- **WHEN** a proposal declares `- Intent: patch` and has no `Note:` line
- **THEN** validation fails and names the change

#### Scenario: Non-releasing intent without a note
- **WHEN** a proposal declares `- Intent: none` and has no `Note:` line
- **THEN** the release section is accepted

### Requirement: Proposal-only changes carry release intent like any other change
Release governance SHALL treat a change that declares no spec deltas (`skip_specs: true` in its OpenSpec metadata) the same as a change with spec deltas. Release intent SHALL depend only on the proposal's `## Release` section.

#### Scenario: Dependency bump as a proposal-only change
- **WHEN** a change set modifies `Cargo.lock` and archives a proposal-only change declaring `- Intent: patch`
- **THEN** release governance counts that change as releasing with intent `patch`

### Requirement: Only archived changes count toward a release
A change SHALL contribute to the change set's release only if the change set archives it, that is, adds it under `openspec/changes/archive/`. Changes that remain active under `openspec/changes/` SHALL NOT contribute release intent.

#### Scenario: Active change does not count
- **WHEN** a change set modifies a shipped input and contains an active, unarchived change declaring `- Intent: minor`, and archives no change
- **THEN** validation fails and reports that a change must be archived before merge

#### Scenario: Previously archived change does not count again
- **WHEN** a change was archived by an earlier change set already on the base ref
- **THEN** its intent does not contribute to the current change set's required version

### Requirement: Shipped inputs require a releasing change
A change set that adds, modifies, deletes or renames at least one shipped input SHALL archive at least one change whose intent is `patch`, `minor` or `major`. Paths that are not shipped inputs SHALL NOT impose any release requirement. The kind of file change (added, modified, deleted, renamed) SHALL NOT impose a minimum bump.

#### Scenario: Source change without a releasing change
- **WHEN** a change set modifies `src/cli/plan.rs` and archives no change with intent `patch` or higher
- **THEN** validation fails and lists `src/cli/plan.rs` as an unreleased shipped input

#### Scenario: Planning and tooling files only
- **WHEN** a change set only adds, modifies, deletes or renames files under `openspec/`, `.specify/`, `.claude/`, `docs/`, `specs/`, `tests/` or `.github/`, none of which is embedded into a shipped binary
- **THEN** validation passes without any archived change, and with `Cargo.toml` unchanged

#### Scenario: Archiving a change in its own change set
- **WHEN** a change set only moves an OpenSpec change directory, including its `.openspec.yaml`, from `openspec/changes/<name>/` to `openspec/changes/archive/<date>-<name>/`, and that change declares `- Intent: none`
- **THEN** validation passes and requires no version bump

#### Scenario: Embedded file change
- **WHEN** a change set modifies a Markdown file that a shipped binary embeds at compile time, such as the skill document served by `core-ops skill`, and archives no change with intent `patch` or higher
- **THEN** validation fails and lists that file as an unreleased shipped input

#### Scenario: Deleting source declares its own magnitude
- **WHEN** a change set deletes a file under `src/` and archives a change declaring `- Intent: patch`
- **THEN** the shipped-input requirement is satisfied and no higher bump is inferred from the deletion

### Requirement: Required version is derived from declared intent
Release governance SHALL compute the required version by applying the highest intent among changes archived in the change set to the `Cargo.toml` package version at the base ref. A `major` intent resets minor and patch to 0, `minor` resets patch to 0, `patch` increments patch, and `none` leaves the version unchanged. The `Cargo.toml` package version at HEAD SHALL equal the required version exactly. The `core-ops` package version recorded in `Cargo.lock` SHALL equal it as well.

#### Scenario: Highest intent wins
- **WHEN** the base version is `2.2.4` and the change set archives one change declaring `minor` and another declaring `patch`
- **THEN** the required version is `2.3.0`

#### Scenario: Over-bumped version
- **WHEN** the base version is `2.2.4`, the highest archived intent is `patch`, and `Cargo.toml` at HEAD declares `2.3.0`
- **THEN** validation fails and reports required `2.2.5` against actual `2.3.0`

#### Scenario: Under-bumped version
- **WHEN** the base version is `2.2.4`, the highest archived intent is `major`, and `Cargo.toml` at HEAD declares `2.2.5`
- **THEN** validation fails and reports required `3.0.0` against actual `2.2.5`

#### Scenario: Version bump without releasing intent
- **WHEN** `Cargo.toml` at HEAD declares a different version than at the base ref and every archived change declares `none`, or no change is archived
- **THEN** validation fails and reports that a version change requires a releasing change

#### Scenario: Lockfile out of sync
- **WHEN** `Cargo.toml` declares the required version but `Cargo.lock` records a different `core-ops` package version
- **THEN** validation fails and names `Cargo.lock`

### Requirement: CHANGELOG section is derived from archived changes
When the required version differs from the base version, `CHANGELOG.md` at HEAD SHALL contain exactly one new section headed `## [<required version>] - <YYYY-MM-DD>`, placed above all previous release sections. Its body SHALL be a `### Changed` heading followed by one bullet per releasing change archived in the change set, using each change's `Note` verbatim, ordered by archive directory name. Sections for previous releases SHALL be unchanged relative to the base ref.

#### Scenario: Matching section
- **WHEN** the change set archives releasing changes `2026-12-01-add-x` (Note "Add X") and `2026-12-02-fix-y` (Note "Fix Y") and the required version is `2.3.0`
- **THEN** a CHANGELOG section `## [2.3.0] - <date>` containing `- Add X` followed by `- Fix Y` passes validation

#### Scenario: Missing or stale section
- **WHEN** the required version is `2.3.0` and `CHANGELOG.md` has no `## [2.3.0]` section, or its bullets differ from the archived notes
- **THEN** validation fails and shows the expected section body

#### Scenario: History rewritten
- **WHEN** a change set edits the body of an existing `## [2.2.4]` section
- **THEN** validation fails and names the altered release section

### Requirement: Release bookkeeping is prepared in the change set
The release tooling SHALL provide a `prepare` operation that, given a base ref, writes the required version into `Cargo.toml` and `Cargo.lock` and writes the derived CHANGELOG section, dated with the current UTC date. Running `prepare` again on an already prepared tree SHALL leave every file unchanged. When the change set archives no releasing change, `prepare` SHALL make no changes and report that no release is required.

#### Scenario: Preparing a release
- **WHEN** the base version is `2.2.4`, the change set archives one change declaring `minor`, and the author runs `prepare`
- **THEN** `Cargo.toml` and `Cargo.lock` declare `2.3.0`, `CHANGELOG.md` gains the derived `## [2.3.0]` section, and validation then passes

#### Scenario: Idempotent re-run
- **WHEN** `prepare` runs twice in a row with the same base ref
- **THEN** the second run modifies no files

#### Scenario: Nothing to release
- **WHEN** every change archived in the change set declares `none`
- **THEN** `prepare` modifies no files and reports that no release is required

### Requirement: Legacy release fragments are rejected
Release governance SHALL reject change sets that add or modify release fragments under `changes/`. The failure SHALL point the author to the `## Release` section of an OpenSpec proposal.

#### Scenario: Old-style fragment
- **WHEN** a change set adds `changes/fix-plan-output.md`
- **THEN** validation fails and explains that release intent belongs in the `## Release` section of an OpenSpec change's `proposal.md`

### Requirement: Validation failures are diagnosable
Every validation failure SHALL name the violated rule and the offending paths, changes or values. Validation SHALL also be available as machine-readable JSON output that carries the same information: the shipped inputs touched, the releasing changes and their intents, the base, required and actual versions, and each failure.

#### Scenario: Multiple failures reported together
- **WHEN** a change set both under-bumps `Cargo.toml` and omits the CHANGELOG section
- **THEN** validation reports both failures in one run

#### Scenario: JSON output
- **WHEN** validation runs with JSON output requested
- **THEN** the output is a single JSON document containing the touched shipped inputs, releasing changes with intents, base, required and actual versions, and the list of failures

### Requirement: Master publishes a release when the version is new
When master validation passes and no release tagged `v<Cargo.toml version>` exists, CI SHALL create a GitHub Release with that tag at the pushed commit, with release notes taken from the matching CHANGELOG section and the built release artifacts attached. When the tag already exists, CI SHALL skip publication without failing. CI SHALL NOT push commits to master.

#### Scenario: Releasing merge
- **WHEN** a merge raises `Cargo.toml` from `2.2.4` to `2.3.0` and no `v2.3.0` release exists
- **THEN** CI publishes release `v2.3.0` at the merge commit with the `## [2.3.0]` section as its notes

#### Scenario: Non-releasing merge
- **WHEN** a merge leaves `Cargo.toml` at `2.2.4` and release `v2.2.4` already exists
- **THEN** CI skips publication and the workflow succeeds

#### Scenario: No bot commits
- **WHEN** CI publishes a release
- **THEN** master's history contains no commit authored by CI for that release

### Requirement: Shipped inputs are an explicit allowlist
Release governance SHALL classify a changed path as a shipped input exactly when it is under `src/` or `systemd/`; is `build.rs`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `README.md` or `LICENSE`; or is a file embedded into a shipped binary at compile time. Every other path SHALL be classified as not shipped.

#### Scenario: Embedded file classification
- **WHEN** a change set modifies a file that a shipped binary embeds at compile time and that lies outside `src/`
- **THEN** release governance classifies that file as a shipped input

#### Scenario: Unlisted path
- **WHEN** a change set modifies `flake.nix`
- **THEN** release governance classifies it as not shipped

### Requirement: Non-releasing change sets add no CHANGELOG release section
When the required version equals the base version, `CHANGELOG.md` SHALL NOT gain a release section. Text outside release sections, such as the file header, MAY change.

#### Scenario: Release section without releasing intent
- **WHEN** every change archived in the change set declares `- Intent: none` and `CHANGELOG.md` gains a `## [2.2.5]` section
- **THEN** validation fails and names the unexpected section

#### Scenario: Header edit
- **WHEN** a non-releasing change set only edits the CHANGELOG introduction above the release sections
- **THEN** validation passes

### Requirement: Master validates each push as one change set
On every push to master, CI SHALL re-run validation using as base ref the commit master pointed to before the push, so that a multi-commit push is validated as one change set regardless of merge method.

#### Scenario: Rebase-merged pull request
- **WHEN** a push adds commit A, which archives a change declaring `minor`, and commit B, which runs `prepare`
- **THEN** master validation evaluates A and B together and passes

### Requirement: Release job runs only on master pushes
The `release` job in `.github/workflows/ci.yml` SHALL run only when the event is a push and the ref is `refs/heads/master`, and only after the per-architecture release builds succeed. It SHALL use the workflow's own token with `contents: write` and no other credential. A release it publishes SHALL be titled `core-ops v<version>`.

#### Scenario: Pull request run
- **WHEN** CI runs for a pull request
- **THEN** the `release` job is skipped and nothing is published

#### Scenario: Release title
- **WHEN** a master push publishes release `v3.0.0`
- **THEN** the GitHub Release is titled `core-ops v3.0.0`

### Requirement: Releases are published only from the CI workflow
GitHub Releases SHALL be published only by the `release` job in `.github/workflows/ci.yml`. No separate release workflow (such as `release-binary.yml`) SHALL exist, and the E2E gate workflow SHALL have read-only repository permissions.

#### Scenario: Workflow inventory
- **WHEN** the `.github/workflows/` directory on `master` is inspected
- **THEN** only `ci.yml` contains release publication, and no `release-binary.yml` exists

### Requirement: Stuck draft release blocks publication
Before publishing, the release job SHALL check the state of the release for `v<version>`. A draft release SHALL NOT count as an existing release for the publication skip: the job SHALL fail with an error that names the tag and tells the maintainer to finalize or delete the draft. Any unexpected release state SHALL also fail the job.

#### Scenario: Draft left by a partial run
- **WHEN** a master push finds a draft release `v3.0.0`
- **THEN** the release job fails with `a DRAFT release for v3.0.0 exists from a partial prior run` and does not publish

### Requirement: Missing CHANGELOG section blocks publication
The release job SHALL take the release notes from the text between `## [<version>]` and the next `## [` heading in `CHANGELOG.md`. If that text is empty, the job SHALL fail and tell the maintainer to run `core-ops-release prepare` in the pull request.

#### Scenario: No section for the version
- **WHEN** the release job runs for `v3.0.1` and `CHANGELOG.md` has no `## [3.0.1]` section
- **THEN** the job fails with `CHANGELOG.md has no '## [3.0.1]' section` and no release is created
