# core-ops Development Guidelines

Auto-generated from all feature plans. Last updated: 2026-05-05

## Active Technologies
- Rust 2021 + clap 4, serde / serde_json, miette, thiserror, tempfile (015-controller-state-lifecycle)
- JSON state file at `/var/lib/core-ops/status.json` (atomic write via tempfile) (015-controller-state-lifecycle)
- Rust 2021 (stable toolchain), as established by the existing `core-ops` crate at v1.0.0; this feature is the trigger for the v2.0.0 major bump. + `clap` 4.5 (derive), `serde` 1.0 (derive), `serde_yaml` 0.9, `serde_json` 1.0, `miette` 7.2 (fancy diagnostics), `thiserror` 1.0, `tempfile` 3.10. No new runtime dependencies are required by this feature. (016-source-repository-layout)
- Source repository on filesystem (input); existing canonical status snapshot at `/var/lib/core-ops/status.json` (output). The status snapshot gains a `layout-version: "1"` field to record which layout produced it. (016-source-repository-layout)
- Rust 2021 (existing toolchain) + clap 4.5 (derive), serde 1.0, serde_yaml 0.9, serde_json 1.0, miette 7.2 (fancy diagnostics), thiserror 1.0, tempfile 3.10. **No new runtime dependencies.** Git invocation via `std::process::Command::new("git")` following the established pattern at `src/cli/init.rs:52`, `src/io/repo.rs:1312/1343/1372`, `src/io/release_governance.rs:367/440`, `src/cli/verification.rs:2068/2086/2090/2103`. (017-real-world-validation)
- Existing `/var/lib/core-ops/status.json` for init'd mode (unchanged). Stateless plan writes nothing under `/var/lib/`; stateless apply writes audit + status with path-based provenance (see FR-013); stateless explain writes nothing. Operator-explicit `--audit-dir` honored across both modes (see FR-012 plus 2026-05-05 clarification). (017-real-world-validation)

- Rust 2021 — clap 4, serde, miette, serde_json, serde_yaml
- GitHub Actions — ubuntu-latest runners, `gh` CLI, `rustup`

## Project Structure

```text
src/                          # Rust source (core-ops, core-ops-verify, core-ops-release)
tests/integration/            # Distribution and behavioral integration tests
.github/workflows/            # CI (ci.yml) and E2E gate (e2e-gate.yml)
specs/                        # Feature specifications and plans
changes/                      # Release intent fragments
```

## Commands

```bash
cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --bin core-ops-release -- validate --base-ref origin/master
```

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

## Recent Changes
- 017-real-world-validation: Added Rust 2021 (existing toolchain) + clap 4.5 (derive), serde 1.0, serde_yaml 0.9, serde_json 1.0, miette 7.2 (fancy diagnostics), thiserror 1.0, tempfile 3.10. **No new runtime dependencies.** Git invocation via `std::process::Command::new("git")` following the established pattern at `src/cli/init.rs:52`, `src/io/repo.rs:1312/1343/1372`, `src/io/release_governance.rs:367/440`, `src/cli/verification.rs:2068/2086/2090/2103`.
- 016-source-repository-layout: Added Rust 2021 (stable toolchain), as established by the existing `core-ops` crate at v1.0.0; this feature is the trigger for the v2.0.0 major bump. + `clap` 4.5 (derive), `serde` 1.0 (derive), `serde_yaml` 0.9, `serde_json` 1.0, `miette` 7.2 (fancy diagnostics), `thiserror` 1.0, `tempfile` 3.10. No new runtime dependencies are required by this feature.
- 015-controller-state-lifecycle: Added Rust 2021 + clap 4, serde / serde_json, miette, thiserror, tempfile


<!-- MANUAL ADDITIONS START -->
<!-- MANUAL ADDITIONS END -->
