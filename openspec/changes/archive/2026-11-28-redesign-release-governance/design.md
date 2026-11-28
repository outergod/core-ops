## Context

See proposal.md (Why) for the motivation and `specs/release-governance/spec.md` for the required behavior. Current state relevant to the approach:

- `core-ops-release` (`src/bin/core-ops-release.rs`, `src/core/release_governance.rs`, `src/io/release_governance.rs`; about 1,400 lines) has three subcommands: `validate`, `changelog` and `promote`. `validate` already diffs `--base-ref..--head-ref` through `git` and compares `Cargo.toml` versions, so that machinery is reused.
- `ci.yml` runs `validate --base-ref HEAD^` in the `ci` job, which checks out with `fetch-depth: 2` and no tags. The release job mints a GitHub App token, runs `promote`, pushes a `[skip ci]` commit to master, then runs `gh release create` with notes extracted from CHANGELOG by `awk`.
- The fragment format has `scope` and `release_preparation` fields. `scope` is parsed (`release_governance.rs:68`) but never rendered: the CHANGELOG renderer only emits a single `### Changed` heading (`:443`).
- `src/cli/skill.rs:32` embeds `specs/016-source-repository-layout/skill/SKILL.md` via `include_bytes!`. It is the only `include_bytes!`/`include_str!` in `src/`.
- OpenSpec 1.11's change metadata (`.openspec.yaml`) is validated against a fixed schema that drops unknown keys. It supports `skip_specs: true` for changes without spec deltas.

## Goals / Non-Goals

**Goals:**
- Exactly one human-authored statement of release intent per change.
- Every release fact (version, CHANGELOG section, release notes) is derived from that intent and fully determined inside the PR.
- No CI write access to master.

**Non-Goals:**
- Detecting breaking changes automatically (for example by snapshotting the clap command tree or JSON schemas). This is a candidate follow-up that would add a lower bound on top of declared intent.
- Changing release cadence, artifact set, or the `ci.yml` build matrix.
- Relocating `SKILL.md` or other load-bearing files out of `specs/`. That is a separate migration change.
- Retroactively converting historical fragments or CHANGELOG sections.

## Decisions

### D1: Intent lives in a `## Release` section of `proposal.md`
The section has two list lines, `- Intent: <value>` and `- Note: <text>`, parsed by heading and line prefix.
- *Alternative: `.openspec.yaml` field.* Rejected: OpenSpec's schema drops unknown keys on write, so the value would not survive tooling round-trips.
- *Alternative: keep `changes/<id>.md` fragments.* Rejected: it keeps two meanings of "change" in one repository and a second artifact per PR.
- *Alternative: conventional commits (release-plz / git-cliff).* Rejected: intent would move into unreviewed commit messages, it implies batched release PRs, and those PRs still need a non-default token to trigger CI.

### D2: Proposal-only changes use OpenSpec's native `skip_specs: true`
There is no escape hatch for trivial changes. A dependency bump or one-line fix is a proposal-only change: `openspec new change`, a short proposal with a Release section, `skip_specs: true`, `openspec archive`.
- *Alternative: fragment escape hatch for non-spec work.* Rejected (user decision): uniformity over ceremony savings.

### D3: Shipped inputs are an explicit allowlist; embedded files are enforced by a test
The allowlist is the one in the spec. Embedded files are covered by a unit test that scans `src/**/*.rs` for `include_bytes!`/`include_str!` targets and asserts that every resolved path is classified as a shipped input. Until `SKILL.md` is relocated, its current path is listed explicitly.
- *Alternative: denylist with a releasable default (today's model).* Rejected: it is the source of the tooling false positives, and every new non-shipped directory needs a code change.
- *Alternative: derive inputs from Cargo dep-info (`target/release/core-ops.d`).* Rejected for now: validation would require a build, and the CI `ci` job would have to order build before validate. Recorded under Open Questions.

### D4: Base version is read from `Cargo.toml` at the base ref, not from tags
CI checkouts carry no tags (`fetch-depth: 2`), and because every version bump is published, the version at the base ref equals the latest tag. Reading the base version from git at the base ref reuses existing machinery.

### D5: The version must match exactly
"At least" matching let a PR declare `patch` while bumping `minor`, so CHANGELOG and version could disagree. With intent as the single source, the version is a pure function of it. To release a bigger bump, declare a bigger intent.

### D6: Bookkeeping happens in the PR via `prepare`; CI only publishes
`prepare` reads the same diff that `validate` reads and writes `Cargo.toml`, the `core-ops` entry in `Cargo.lock`, and the CHANGELOG section.
- **Date handling.** When a section for the required version already exists with a matching body, its date is preserved. This makes re-runs idempotent across days.
- **Stale sections.** Any CHANGELOG release section that is new relative to the base ref but carries a different version (left behind by a rebase that changed the base) is replaced.
- **What CI does.** The master job validates with `--base-ref ${{ github.event.before }}`. It keeps the existing draft-release guard (fail loudly on a draft release) and calls `gh release create` with notes extracted from the committed CHANGELOG section.
- *Alternative: keep post-merge promote.* Rejected: it is the only reason for the GitHub App, the ruleset bypass and two secrets.

### D7: Drop `scope` and `release_preparation`
`scope` was never rendered. `release_preparation` existed to allow metadata-only PRs. Under the new model a `Cargo.toml` bump is itself a shipped input and must be backed by a releasing change, so the concept is subsumed.

### D8: CHANGELOG keeps its Keep-a-Changelog shape; managed markers retire
New sections are inserted above the newest existing release section with a single `### Changed` heading, as today. The `## [Unreleased]` heading and the `core-ops-release:start/end` markers are removed by this change. Validation compares only `## [x.y.z]` release sections against the base, so the header can still be edited freely.

### D9: "Archived in the change set" means added under `openspec/changes/archive/*/proposal.md` in `base..HEAD`
Git rename detection reports archiving as a rename whose destination is under `archive/`. Creating and archiving a change in the same PR shows up as an add. Both are treated as "archived in this change set". A proposal edited under `archive/` in a later PR is not re-counted, because it is a modification, not an add.

### D10: `openspec/config.yaml` lands with this change
It carries the project context (stack, principle summary, gates) and the `rules.proposal` entry requiring a `## Release` section with `Intent` and `Note`. The remaining rules (constitution check, decision logging, requirement naming, task checklist) depend on files the adopt-openspec change will move, so they land there.

## Constitution Check

- **3 Simplicity**: net removal. Promote, fragment parsing, the bot push loop and four repository-settings dependencies go away.
- **4 Explicit failure / 7 Observability**: every failure names its rule and offenders; JSON output stays (spec: Validation failures are diagnosable).
- **8 Safe defaults**: this is a deliberate shift from fail-closed (unknown paths releasable) to fail-open (unknown paths exempt). It is justified because the allowlist is small and stable, embedded files are enforced by test (D3), and the old default produced systematic false positives that train people to over-declare.
- **9 Conservative evolution**: the contributor workflow and the `core-ops-release` CLI break, so this change declares `major`.
- **10 Tests define the contract**: the `test_release_governance_*` suite is rewritten around the spec scenarios. **VM-scenario exemption**: no host-visible behavior of `core-ops` changes. This affects release tooling and CI only.
- **12 Provenance**: the canonical version stays `Cargo.toml`. Release tags remain at the merged commit.
- **13 Release governance**: intent stays explicit and machine-checkable, with the proposal's Release section as the intent artifact. `Cargo.toml`, `CHANGELOG.md` and intent are still updated together in one change set, and CI still rejects PRs missing any of them. No constitution amendment is required.

## Risks / Trade-offs

- [A new shipped directory (say, `assets/`) is added without updating the allowlist, so changes to it go unreleased] → the embedded-file test catches compile-time inclusion. The tarball manifest in `ci.yml` is short and reviewed. A follow-up could derive the list from dep-info (Open Questions).
- [The CHANGELOG date is the prepare date, not the merge date] → accepted. The GitHub Release carries the exact publication time.
- [Concurrent PRs conflict on `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md`] → rebase and re-run `prepare`, which recomputes the version and replaces the stale section (D6). There is a single maintainer, so this is low-frequency.
- [Proposal-only changes add ceremony to tiny fixes] → accepted trade-off (D2). It takes two CLI commands and about 10 lines.
- [This change's own PR is validated by the new rules it introduces] → intended. CI runs `core-ops-release` from the PR tree, so the PR must pass the new rules: archive this change with `Intent: major` and run `prepare`, resulting in 3.0.0.

## Migration Plan

1. Implement on a branch. The PR archives this change, runs `prepare` (2.2.4 → 3.0.0), deletes `changes/README.md`, and removes the CHANGELOG `[Unreleased]` block and markers.
2. Merge. The release job from the merge commit's own `ci.yml` (no promote, no App token) publishes `v3.0.0`.
3. After `v3.0.0` publishes successfully, remove the App bypass actor from the master ruleset and delete `APP_ID` and `APP_PRIVATE_KEY`. Uninstall the App if nothing else uses it.
4. **Rollback**: revert the merge commit. Because step 3 happens only after a successful release, the old workflow's App prerequisites are still in place if a revert is needed before then.

## Open Questions

- Should shipped inputs eventually be derived from Cargo dep-info plus the tarball manifest instead of an allowlist? This is deferrable: it changes implementation, not the spec's classification contract.
- Should a follow-up add public-surface snapshots (CLI tree, `status.json` schema, source-layout schema) as a lower bound on declared intent?
