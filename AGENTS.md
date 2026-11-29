# CoreOps Development Guidelines

CoreOps (`core-ops`) is a Rust 2021 controller that reconciles Fedora CoreOS
hosts (Quadlet, systemd units, mounts) from a declarative source repository.
Principles live in `docs/constitution.md`.

## Stack

- Binaries: `core-ops` (controller), `core-ops-verify` (VM verification
  harness), `core-ops-release` (release governance)
- Crates: clap 4 (derive), serde with serde_json/serde_yaml, miette, thiserror,
  tempfile, log with systemd-journal-logger, time
- Runtime surfaces: Git CLI, systemd, Podman/Quadlet; persisted status at
  `/var/lib/core-ops/status.json`
- Toolchain and tools: `nix develop` (Rust from `rust-toolchain.toml`,
  OpenSpec, `gh`, libvirt); CI runs on GitHub Actions

## Project Structure

```text
src/                 # Rust source (core-ops, core-ops-verify, core-ops-release)
systemd/             # Shipped systemd units
skill/               # Bundled agent skill served by `core-ops skill` (shipped)
tests/unit/          # Unit tests
tests/integration/   # Integration tests
tests/fixtures/      # Fixtures, including accepted VM verification scenarios
openspec/            # OpenSpec: current specs and active/archived changes
specs/               # Frozen Spec Kit feature history (001-017); do not edit
docs/                # Developer docs, constitution.md, ADRs
examples/            # Example source repositories
.github/workflows/   # CI (ci.yml) and E2E gate (e2e-gate.yml)
```

## Commands

```bash
cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --bin core-ops-release -- validate --base-ref origin/master
```

## OpenSpec Workflow

OpenSpec comes from the dev shell (`nix develop`), pinned in `flake.nix`. Its
skills are installed globally once per machine with
`openspec init --tools claude,codex`. Start with the `/openspec` router or use
`/openspec-propose`, `/openspec-apply-change` and `/openspec-archive-change`
directly. `openspec/specs/` is the current behavioral truth; `specs/0NN-*` is
frozen history. See `docs/development.md`.

## Release Governance

Release intent lives in the OpenSpec change behind the work. Every
`proposal.md` ends with:

```md
## Release

- Intent: none | patch | minor | major
- Note: One-line CHANGELOG entry (required unless the intent is none)
```

Declare `major` whenever a public CLI, file format or contract is removed or
renamed; governance cannot detect breaking changes itself. Work without spec
deltas (dependency bumps, small fixes) is a **proposal-only change**:
`openspec new change <name>`, a short proposal with a Release section,
`skip_specs: true` in its `.openspec.yaml`, then `openspec archive <name>`.

**Shipped inputs** are `src/`, `systemd/`, `build.rs`, `Cargo.toml`,
`Cargo.lock`, `rust-toolchain.toml`, `README.md`, `LICENSE`, and files embedded
via `include_bytes!`/`include_str!` (`EMBEDDED_SHIPPED_INPUTS` in
`src/core/release_governance.rs`; a unit test enforces the list). A change set
that touches a shipped input must archive at least one change with intent
`patch` or higher. All other paths are exempt.

Release bookkeeping happens in the PR:

```bash
openspec archive <name>        # only changes archived in the change set count
cargo run --bin core-ops-release -- prepare --base-ref origin/master
cargo run --bin core-ops-release -- validate --base-ref origin/master
```

`prepare` sets `Cargo.toml` and `Cargo.lock` to the base version bumped by the
highest archived intent (validation requires an exact match) and writes the
`## [x.y.z] - <date>` CHANGELOG section from the archived notes. It is
idempotent; re-run it after a rebase. Never edit earlier release sections.

On a master push, CI validates the pushed range as one change set and, when
release `v<Cargo.toml version>` does not exist yet, publishes it with notes from
the committed CHANGELOG section. CI never pushes to master and needs no GitHub
App or extra secrets.

## Code Style

Follow standard Rust conventions. No new abstractions without justification.

## Verification Harness Playbook

When working on feature or regression changes in this repository, agents MUST
treat VM-backed `core-ops-verify run` execution as the authoritative
verification path for end-to-end scenario coverage. Use `cargo test` only for
deterministic internal unit/integration coverage — it is not a substitute for
live host validation.

The detailed contracts and examples currently live under
`specs/008-e2e-verification-harness/`, but the scenario-generation and
regression-verification workflow is now a repo-wide development practice, not
just a one-off feature artifact.

### Mandatory E2E Scenario Authoring

E2E scenario authoring is **not optional** for host-visible behavior. Every
change to externally visible host behavior (systemd, Podman/Quadlet, mounts,
filesystem state on a real host) and every regression fix in that behavior must
have a corresponding accepted scenario before the work is considered complete
(constitution §10). Changes that do not touch host behavior record an explicit
exemption in the change's `design.md` or `tasks.md` instead.

**For every host-visible feature (non-negotiable)**:
1. Author a candidate scenario covering the feature's primary behavioral claim
2. Place it in `tests/fixtures/verification/scenarios/` with
   `source: accepted` once the claim is stable
3. Scenario class must match the feature type: `convergence`, `idempotency`,
   `upgrade_transition`, etc.
4. The scenario is the live-host proof that `cargo test` cannot provide

**For every regression fix (non-negotiable)**:
1. Create a repository-history fixture under
   `tests/fixtures/verification/repos/<fix-name>-history/` with at least two
   revisions: the pre-fix state and the post-fix state
2. The fixture must use the layered repo format (`services/` + `hosts/`) if it
   involves config files — the simple `quadlets/` format does not support
   `managed_config_paths`
3. Author an accepted scenario with `scenario_classes: [regression_detection]`
   referencing `fixtures.repository_evolution`
4. The scenario's key assertion must directly test the behavioral claim of the
   fix (e.g., "1 restart" for a planner restart fix)
5. Preserve the scenario in the accepted corpus permanently — it is the
   permanent regression guard

**Workflow for regression scenarios**:
```
1. Create repo fixture: tests/fixtures/verification/repos/<name>-history/
     <revision-1>/  — state that exposed the bug
     <revision-2>/  — state after the fix applies correctly
2. Author scenario YAML in tests/fixtures/verification/scenarios/
     source: accepted
     scenario_classes: [regression_detection]
     fixtures.repository_evolution.history_fixture: <path>
     assertions: include the specific behavioral check (e.g., "1 restart")
3. Validate scenario parses: cargo test --test mod verification_cli
4. Run on live VM: core-ops-verify run --scenario <path>
5. Mark the implementation task complete only after step 4 passes
```

**Layered repo format** (required for config-file scenarios):
```
<revision>/
  services/<name>/<name>.container        ← container quadlet with EnvironmentFile=
  services/<name>/config/etc/<path>       ← config file (target: /etc/<path>)
  hosts/<hostname>/host.yaml              ← host: <hostname>\nservices:\n  - <name>
```
Use `action.host: <hostname>` in the scenario step to pass `--host <hostname>`
to `core-ops apply`, matching the hostname in `host.yaml`.

### Scenario / Bundle Generation Rules

- **Testing an existing accepted feature**:
  - Prefer rerunning an accepted scenario from
    `tests/fixtures/verification/scenarios/`
  - Use:
    - `core-ops-verify run --scenario <accepted-scenario>`
    - or `core-ops-verify run --accepted-dir tests/fixtures/verification/scenarios --ci`
- **Testing a new feature before acceptance**:
  - Generate or author a candidate under
    `tests/fixtures/verification/generated_candidates/`
  - Review the candidate for stable behavioral claims, supported taxonomy, and
    durable assertions before promoting it into the accepted corpus
- **Testing a regression or real bug reproduction**:
  - Create or extend a repository-history fixture under
    `tests/fixtures/verification/repos/`
  - Author or promote an accepted scenario that references
    `fixtures.repository_evolution`
  - Keep accepted regression scenarios in
    `tests/fixtures/verification/scenarios/` permanently after the fix is
    validated

### Agent Workflow By Use Case

1. **Existing accepted scenario rerun**
   - Find the accepted scenario in
     `tests/fixtures/verification/scenarios/`
   - Run it directly
   - Inspect the artifact bundle and report output

2. **New feature coverage**
   - Start from the feature specification
   - Generate a candidate with `core-ops-verify generate`
   - Review and normalize the candidate
   - Promote it into `tests/fixtures/verification/scenarios/` only after the
     scenario adds stable coverage

3. **Regression reproduction and promotion**
   - Encode the pre-fix and post-fix revision sequence in a repository-history
     fixture
   - Add a regression-detection scenario that references that history
   - Validate the failure before the fix and the pass after the fix
   - Preserve the accepted scenario as a permanent regression entry

### Expected Bundle Outputs

- Every verification run should retain:
  - scenario definition
  - harness log
  - console log
  - CoreOps command output
  - assertion results
- Failed regression-oriented runs should also retain:
  - `failure-summary.txt`
  - `regression-summary.txt`
  - `promotion-status.txt` for accepted regression scenarios

### Operational Notes

- If no libvirt override is set, verification uses local libvirt
  (`qemu:///system`)
- Remote hypervisor selection uses `CORE_OPS_VERIFY_VM_HOST` or
  `CORE_OPS_VERIFY_LIBVIRT_URI`
- VM-backed runs normally also require
  `CORE_OPS_VERIFY_CORE_OPS_BIN=target/debug/core-ops`
