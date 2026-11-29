# Spec Delta

## ADDED Requirements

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
