## MODIFIED Requirements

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

## ADDED Requirements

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
