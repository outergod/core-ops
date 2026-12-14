## MODIFIED Requirements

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

### Requirement: Entrypoint states minimal trust story
The `## Trust and release model` section SHALL state that CoreOps modifies host-level systemd and Quadlet artifacts in explicitly configured locations. It SHALL name plan output, apply and verification reports, persisted provenance and status, and release identity with changelog continuity as audit surfaces. It SHALL state that recovery happens through explicit reconciliation and retry/rollback.

#### Scenario: Trust story content
- **WHEN** an evaluator wants to know what CoreOps changes and how to audit or reverse it
- **THEN** `## Trust and release model` answers what is modified, which surfaces show what happened, and how recovery works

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

### Requirement: Release metadata workflow artifact
Each per-architecture build SHALL write `release-metadata.json` with `latest_release_identity` (`v<Cargo.toml version>`), `release_gate_status` and `accepted_verification_status` (both `passed`), `artifact_availability`, `verification_environment` (`fedora-coreos-self-hosted@2026-04-fcos`) and `credibility_location` (`README.md#trust-and-release-model`). It SHALL be generated, not copied from the test fixture.

#### Scenario: Metadata for amd64
- **WHEN** the amd64 build runs at version `3.0.0`
- **THEN** its `release-metadata.json` has `latest_release_identity` `v3.0.0` and lists `amd64 raw binary`, `amd64 tar.gz + checksums`, `systemd unit files`, `LICENSE`, `CHANGELOG.md` and `README.md`

## ADDED Requirements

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

## REMOVED Requirements

### Requirement: Credibility section shows live status badges
**Reason**: The `## Credibility` section is gone; the badges moved directly below the tagline.
**Migration**: See "README shows live status badges".

### Requirement: Credibility section lists published artifacts
**Reason**: The artifact table moved into `## Trust and release model`.
**Migration**: See "Trust and release model lists published artifacts".
