# distribution Specification

## Purpose

Distribution covers how core-ops reaches outside operators: the public README entrypoint, licensing, the version identity each binary reports, the release artifacts CI builds and attaches to each release, and the protected E2E gate that guards them. When releases are published is governed by release-governance.

## Requirements

### Requirement: Entrypoint README sections
The repository root `README.md` SHALL be the project entrypoint. It SHALL contain the headings `# CoreOps`, `## How it works`, `## Why CoreOps exists`, `## What CoreOps Is Not`, `## Real-world examples`, `## Quick start`, `### Supported systems`, `## Trust and release model`, `## AI Authorship`, `## Target audience`, `## License` and `## Further reading`, in this order. The text between the badges and `## How it works` SHALL introduce CoreOps and name `plan`, `apply` and `status`.

#### Scenario: Required headings present
- **WHEN** an evaluator opens `README.md`
- **THEN** every listed heading is present in the listed order, so the framing, architecture, goals, non-goals, examples, installation, support boundary, trust and release model, authorship and audience can each be found under a fixed heading

### Requirement: Entrypoint states support boundary
The `### Supported systems` section SHALL state that Fedora CoreOS is supported, that other systemd-based hosts are expected to work but are untested, and that non-systemd environments are unsupported. It SHALL also state that running CoreOps from a container is not a supported consumption method, because CoreOps operates directly on host-level systemd state.

#### Scenario: Support classes and container mode
- **WHEN** an evaluator reads `### Supported systems`
- **THEN** it contains `**Supported:** Fedora CoreOS`, `other systemd-based hosts (untested)` and `**Unsupported:** non-systemd environments`, and it states that running CoreOps from a container is not a supported consumption method

### Requirement: Entrypoint states non-goals
The `## What CoreOps Is Not` section SHALL state that CoreOps is not Kubernetes or general container orchestration, not a replacement for systemd, not generic imperative configuration management, not a custom templating language or DSL, and not fleet orchestration across many hosts at this stage.

#### Scenario: Unsupported use cases are excluded
- **WHEN** an evaluator asks whether CoreOps is meant for orchestration, templating or generic configuration management
- **THEN** `## What CoreOps Is Not` explicitly excludes each of them

### Requirement: Entrypoint discloses AI authorship
The `## AI Authorship` section SHALL state that CoreOps is developed with AI assistance, that AI influences how the system is produced rather than how it behaves, and that behavioral guarantees come from the specification, the test corpus and the release gate.

#### Scenario: Authorship disclosure
- **WHEN** an evaluator reads `## AI Authorship`
- **THEN** it discloses AI-assisted development and names the specification, test corpus and release gate as the source of behavioral guarantees

### Requirement: Entrypoint states minimal trust story
The `## Trust and release model` section SHALL state that CoreOps modifies host-level systemd and Quadlet artifacts in explicitly configured locations. It SHALL name plan output, apply and verification reports, persisted provenance and status, and release identity with changelog continuity as audit surfaces. It SHALL state that recovery happens through explicit reconciliation and retry/rollback.

#### Scenario: Trust story content
- **WHEN** an evaluator wants to know what CoreOps changes and how to audit or reverse it
- **THEN** `## Trust and release model` answers what is modified, which surfaces show what happened, and how recovery works

### Requirement: Entrypoint shows project logo
`README.md` SHALL display the project logo from `docs/core-ops.svg` above the first section.

#### Scenario: Logo rendered
- **WHEN** `README.md` is rendered
- **THEN** it shows the image `docs/core-ops.svg` with alt text `CoreOps logo`, followed by the project tagline

### Requirement: Project is licensed AGPLv3+
The project SHALL be distributed under the GNU Affero General Public License version 3 or later. The root `LICENSE` file SHALL state this, include the `AGPLv3+` short form and point to the full license text at gnu.org. `Cargo.toml` SHALL declare `license = "AGPL-3.0-or-later"`, and `README.md` SHALL contain a `## License` section that links to `LICENSE`.

#### Scenario: License discoverable from the repository
- **WHEN** an evaluator looks for the governing license
- **THEN** `LICENSE` names the GNU Affero General Public License and `AGPLv3+`, and `README.md` names `AGPLv3+` and links to `LICENSE`

### Requirement: CLI help names the governing license
`core-ops --help` SHALL exit 0 and end with a `License:` block reading `GNU Affero General Public License version 3 or later (AGPLv3+)`.

#### Scenario: License in help output
- **WHEN** an operator runs `core-ops --help`
- **THEN** the output contains `GNU Affero General Public License version 3 or later` and `AGPLv3+`

### Requirement: Code of conduct is published
The repository root SHALL contain `CODE_OF_CONDUCT.md`, headed `# Code of Conduct`, and `README.md` SHALL link to it.

#### Scenario: Code of conduct discoverable
- **WHEN** a contributor follows the links in `README.md`
- **THEN** they reach `CODE_OF_CONDUCT.md`, which starts with `# Code of Conduct`

### Requirement: Changelog follows Keep a Changelog
The root `CHANGELOG.md` SHALL start with `# Changelog`, state that its format is based on Keep a Changelog, and keep one `## [<version>] - <YYYY-MM-DD>` section per release, newest first, down to `## [0.1.0]`. It SHALL NOT contain `core-ops-release:start` managed markers. `README.md` SHALL link to `[CHANGELOG.md](CHANGELOG.md)` as the release history.

#### Scenario: Changelog structure
- **WHEN** an evaluator opens `CHANGELOG.md`
- **THEN** it has the Keep a Changelog header, dated release sections from the current version down to `## [0.1.0]` (including `## [0.6.0]`), and no managed markers

### Requirement: README documents binary installation
The `## Quick start` section SHALL name `x86_64` (`amd64`) and `aarch64` (`arm64`) as the distributed architectures and list the bundle contents. It SHALL give the commands `tar -xzf core-ops-linux-<arch>.tar.gz`, `install -m 0755 core-ops-linux-<arch> /usr/local/bin/core-ops`, and `install -m 0644` of `core-ops.service` and `core-ops.timer` into `/etc/systemd/system/`.

#### Scenario: Install sequence documented
- **WHEN** an operator follows `## Quick start`
- **THEN** the section lists the bundle files and gives the extract and install commands for the binary and both unit files

### Requirement: README documents unattended timer setup
The `## Quick start` section SHALL document unattended execution through the canonical `core-ops.service` and `core-ops.timer` units: install both units, run `systemctl daemon-reload`, run `core-ops init <repository-url> <ref>` once, and run `systemctl enable --now core-ops.timer`. It SHALL point to `systemctl edit core-ops.service` for drop-in overrides.

#### Scenario: Timer activation documented
- **WHEN** an operator wants core-ops to run unattended
- **THEN** the README gives the one-time `core-ops init` step followed by `systemctl enable --now core-ops.timer`

### Requirement: README documents a first-interaction check
The `## Quick start` section SHALL tell an installed operator to run `core-ops --version` and `core-ops status`. It SHALL state that a valid installation reports a build identity, exposes current system state and produces stable, inspectable output.

#### Scenario: Smoke check after install
- **WHEN** an operator has installed the binary
- **THEN** `## Quick start` gives the commands to run and the expected outcome

### Requirement: README links the real-world examples
`README.md` SHALL contain a `## Real-world examples` section placed before `## Quick start`. It SHALL link each of the five example repositories `examples/01-caddy-whoami`, `examples/02-nextcloud`, `examples/03-immich`, `examples/04-traefik-authelia` and `examples/05-observability`, each with a one-line purpose statement.

#### Scenario: Examples discoverable from the entrypoint
- **WHEN** an evaluator reads `README.md` from the top
- **THEN** `## Real-world examples` links all five `examples/<NN-slug>` directories with a one-line purpose each, and `## Quick start` follows it

### Requirement: README offers a no-init plan check
The `## Real-world examples` section SHALL give the command `core-ops plan --source-repo examples/01-caddy-whoami --host example` and state that it needs no prior `core-ops init` and writes nothing under `/var/lib/core-ops/`. The command uses the repository's `examples/` directory, which the release bundle does not contain.

#### Scenario: Plan check documented
- **WHEN** an evaluator reads `## Real-world examples`
- **THEN** it gives `core-ops plan --source-repo examples/01-caddy-whoami --host example` and states that the command needs no prior `core-ops init` and writes nothing under `/var/lib/core-ops/`

### Requirement: Version output carries build identity
For `core-ops`, `core-ops-verify` and `core-ops-release`, `--version` and `-V` SHALL exit 0 and print the same line: the binary name, the `Cargo.toml` package version, then ` (<revision>)` when a source revision is known (at most 8 characters), ` [spec: <context>]` when a spec context was embedded, and ` <tree state>` when the build tree state is not `clean`.

#### Scenario: Clean release build
- **WHEN** a binary built from a clean tree at revision `28c88ee` with spec context `specs/010-distribution-readiness/spec.md` runs `core-ops --version`
- **THEN** it prints `core-ops <version> (28c88ee) [spec: specs/010-distribution-readiness/spec.md]`

#### Scenario: Dirty local build
- **WHEN** a binary built from a checkout whose tracked files have unstaged modifications, with no spec context, runs `core-ops -V`
- **THEN** it prints `core-ops <version> (<revision>) dirty`, the same line `--version` prints

### Requirement: Build identity sources
At compile time, the source revision SHALL come from `CORE_OPS_BUILD_REVISION`, falling back to `git rev-parse --short HEAD`. The tree state SHALL come from `CORE_OPS_TREE_STATE`, falling back to `clean` or `dirty` from `git diff`, and is `unknown` when neither is available. The spec context SHALL come from `CORE_OPS_BUILD_SPEC_CONTEXT`. An empty or blank variable SHALL count as unset.

#### Scenario: Explicit overrides
- **WHEN** a build sets `CORE_OPS_BUILD_REVISION=abcdef1234` and `CORE_OPS_TREE_STATE=clean`
- **THEN** `--version` shows revision `abcdef12` and no tree-state suffix

#### Scenario: No git available
- **WHEN** a build runs outside a git checkout with none of the `CORE_OPS_BUILD_*` or `CORE_OPS_TREE_STATE` variables set
- **THEN** `--version` omits the revision and ends with ` unknown`

### Requirement: Release builds embed spec context
The CI release build job and the E2E gate SHALL build with `CORE_OPS_BUILD_SPEC_CONTEXT=specs/010-distribution-readiness/spec.md`, so the binaries they produce report that spec context in `--version`.

#### Scenario: Published binary identity
- **WHEN** an operator runs `--version` on a published `core-ops-linux-<arch>` binary
- **THEN** the output contains `[spec: specs/010-distribution-readiness/spec.md]`

### Requirement: CI checks every pull request and master push
The `ci.yml` workflow SHALL run on every pull request and on every push to `master`. Its `ci` job SHALL run `cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release`, `cargo test` and `cargo clippy --all-targets -- -D warnings`. It SHALL then run `core-ops-release validate`, on pull requests with `--base-ref HEAD^` and on master pushes with the base ref that release-governance prescribes. Any failing step SHALL fail the job.

#### Scenario: Pull request governance feedback
- **WHEN** a pull request is opened or updated
- **THEN** CI builds, tests, lints and runs release-governance validation against the base branch tip without manual intervention

#### Scenario: Failing check blocks downstream jobs
- **WHEN** `cargo clippy` reports a warning in the `ci` job
- **THEN** the job fails and the dependent release-binary build and publication jobs do not run

### Requirement: Release binaries are built for amd64 and arm64
After the `ci` job passes, CI SHALL build `cargo build --release --locked` for the targets `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`, as independent matrix entries that do not cancel each other on failure. The artifacts SHALL use the architecture names `amd64` and `arm64`. Only the `core-ops` binary is packaged.

#### Scenario: Cross-compiled arm64 build
- **WHEN** the build job runs for `aarch64-unknown-linux-gnu`
- **THEN** it installs the aarch64 GNU cross toolchain, links with `aarch64-linux-gnu-gcc`, and produces `core-ops-linux-arm64`

### Requirement: Per-architecture release bundle
For each architecture, CI SHALL produce the raw binary `core-ops-linux-<arch>` and a tarball `core-ops-linux-<arch>.tar.gz` containing that binary, `core-ops.service` and `core-ops.timer` (copied from `systemd/`), `LICENSE`, `CHANGELOG.md` and `README.md`. It SHALL also produce `SHA256SUMS-<arch>` with SHA-256 checksums of the raw binary, both unit files and the tarball.

#### Scenario: Tarball contents
- **WHEN** an operator extracts `core-ops-linux-amd64.tar.gz`
- **THEN** it contains `core-ops-linux-amd64`, `core-ops.service`, `core-ops.timer`, `LICENSE`, `CHANGELOG.md` and `README.md`

### Requirement: Release metadata workflow artifact
Each per-architecture build SHALL write `release-metadata.json` with `latest_release_identity` (`v<Cargo.toml version>`), `release_gate_status` and `accepted_verification_status` (both `passed`), `artifact_availability`, `verification_environment` (`fedora-coreos-self-hosted@2026-04-fcos`) and `credibility_location` (`README.md#trust-and-release-model`). It SHALL be generated, not copied from the test fixture.

#### Scenario: Metadata for amd64
- **WHEN** the amd64 build runs at version `3.0.0`
- **THEN** its `release-metadata.json` has `latest_release_identity` `v3.0.0` and lists `amd64 raw binary`, `amd64 tar.gz + checksums`, `systemd unit files`, `LICENSE`, `CHANGELOG.md` and `README.md`

### Requirement: Build artifacts are uploaded on every CI run
On every pull request and master push where the `ci` job passes, each per-architecture build SHALL upload its bundle directory as a workflow artifact named `core-ops-binary-release-<target>`, which can be downloaded from the run.

#### Scenario: Pull request artifacts
- **WHEN** CI completes for a pull request
- **THEN** the run offers `core-ops-binary-release-x86_64-unknown-linux-gnu` and `core-ops-binary-release-aarch64-unknown-linux-gnu` for download

### Requirement: Published release assets
Every GitHub Release that CI publishes SHALL carry exactly the assets `core-ops-linux-amd64`, `core-ops-linux-arm64`, `core-ops-linux-amd64.tar.gz`, `core-ops-linux-arm64.tar.gz`, `SHA256SUMS-amd64` and `SHA256SUMS-arm64`, all taken from the per-architecture builds of the same workflow run. No other file, including `release-metadata.json` and the standalone unit files, SHALL be attached. When and how a release is published is governed by release-governance.

#### Scenario: Assets from the same run
- **WHEN** a master push publishes release `v3.0.0`
- **THEN** the release carries the six assets built earlier in that run, and no rebuilt or externally sourced binaries

### Requirement: E2E gate runs on non-draft pull requests
The `e2e-gate.yml` workflow SHALL trigger on `pull_request_target` events `opened`, `synchronize`, `reopened` and `ready_for_review`, and SHALL skip draft pull requests. It SHALL run on a `[self-hosted, protected-e2e]` runner in the `homelab-e2e` environment, check out the pull request head SHA without persisted credentials, and hold only read permissions.

#### Scenario: Draft pull request
- **WHEN** a draft pull request is updated
- **THEN** the E2E gate job does not run

#### Scenario: Ready for review
- **WHEN** a draft pull request is marked ready for review
- **THEN** the E2E gate runs against the pull request head commit on the protected runner

### Requirement: E2E gate runs release-gating checks
The E2E gate SHALL run, and fail on, these checks in order: the accepted verification corpus (`core-ops-verify run --accepted-dir tests/fixtures/verification/scenarios --ci --json`, with workspace and artifacts under `/run/core-ops/verification/`), spec and scenario conformance (`core-ops-verify validate --spec specs/010-distribution-readiness/spec.md`), the determinism tests (`cargo test test_evaluation_determinism`) and the environment identity check.

#### Scenario: Corpus failure
- **WHEN** an accepted verification scenario fails during the E2E gate
- **THEN** the gate job fails and later checks do not run

### Requirement: E2E gate pins the binaries under test
The E2E gate SHALL build `core-ops` and `core-ops-verify` with `cargo build --locked` from the checked-out commit. It SHALL export `CORE_OPS_VERIFY_CORE_OPS_BIN` and `CORE_OPS_VERIFY_BIN` pointing at those debug binaries under `CARGO_TARGET_DIR` (default: the workspace `target/`), and SHALL invoke `core-ops-verify` through that path rather than `cargo run`.

#### Scenario: Guest binary is the commit under test
- **WHEN** the E2E gate runs the accepted corpus
- **THEN** the `core-ops` binary installed into verification guests is the one just built from the pull request head

### Requirement: Verification environment identity is versioned
`tests/fixtures/distribution/release-gate-environment.json` SHALL declare the authoritative verification environment with `environment_name`, `system_class` (`Fedora CoreOS`), `runner_definition_ref`, `version_marker`, `reproducibility_notes` and `drift_detection_basis`.

#### Scenario: Fixture declares identity
- **WHEN** a maintainer reads the environment fixture
- **THEN** it names environment `fedora-coreos-self-hosted`, runner definition `self-hosted-fcos-runner-v1` and version marker `2026-04-fcos`

### Requirement: E2E gate checks verification environment identity
The E2E gate SHALL declare the expected environment name and version, and SHALL require the protected runner to supply the actual name, version, runner ref and system class through `CORE_OPS_ACTUAL_VERIFY_*` variables that the workflow does not hardcode. It SHALL fail if any variable is unset. It SHALL pass the fixture and all expected and actual values to `core-ops-verify validate-environment`, whose contract is in verification-harness, and SHALL fail when that command exits non-zero.

#### Scenario: Runner not configured
- **WHEN** the protected runner does not set `CORE_OPS_ACTUAL_VERIFY_RUNNER_REF`
- **THEN** the gate fails with `must be set by protected runner configuration`

#### Scenario: Runner drift
- **WHEN** the runner reports a version marker different from the fixture's `2026-04-fcos`
- **THEN** `validate-environment` exits non-zero and the gate fails

### Requirement: README shows live status badges
`README.md` SHALL show four badges directly below the tagline: the CI workflow status (`actions/workflows/ci.yml/badge.svg`), the E2E gate workflow status (`actions/workflows/e2e-gate.yml/badge.svg`), the latest published release version (`img.shields.io/github/v/release/`) and the license. The status and release badges SHALL update without README edits.

#### Scenario: Badges present
- **WHEN** an evaluator opens `README.md`
- **THEN** the CI, E2E gate, latest-release and license badges appear before the introduction, each linking to its workflow, the latest release or `LICENSE`

### Requirement: Trust and release model lists published artifacts
The `## Trust and release model` section SHALL contain a table listing every entry of `artifact_availability` in `tests/fixtures/distribution/release-metadata.json` (`x86_64 raw binary`, `aarch64 raw binary`, `x86_64 tar.gz + checksums`, `aarch64 tar.gz + checksums`) and the verification environment `fedora-coreos-self-hosted@2026-04-fcos`.

#### Scenario: Artifact rows match the fixture
- **WHEN** the README artifact table is compared with the release-metadata fixture
- **THEN** every artifact the fixture lists appears in the README

### Requirement: README shows a recorded demo
`README.md` SHALL embed `docs/assets/core-ops-demo.gif` before `## How it works` and link its source recording `docs/assets/core-ops-demo.cast` and the script `docs/record-demo.sh` that produces both. The recording SHALL show `core-ops plan`, `core-ops apply` and a converged `core-ops plan` of `examples/01-caddy-whoami` on a Fedora CoreOS host, with no operator-private hostnames, addresses or credentials.

#### Scenario: Demo assets present
- **WHEN** an evaluator opens `README.md`
- **THEN** the demo GIF is shown above `## How it works`, and the linked cast and script exist in the repository

### Requirement: README describes the release process
The `## Trust and release model` section SHALL describe the release process: SemVer intent declared in archived OpenSpec changes, the version and changelog section that `core-ops-release prepare` derives and `core-ops-release validate` checks in the same pull request, and publication by CI on a push to `master`.

#### Scenario: Release process content
- **WHEN** an evaluator wants to know how a release is produced
- **THEN** `## Trust and release model` names archived OpenSpec changes as the source of release intent and does not mention `changes/` fragments or `core-ops-release promote`
