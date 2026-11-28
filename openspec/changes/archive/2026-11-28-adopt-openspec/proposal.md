## Why

Release governance now runs on OpenSpec (archived `redesign-release-governance`, v3.0.0), but the rest of the development workflow still assumes Spec Kit:

- 39 tracked `.specify/` files and 14 `speckit-*` skills are still in the repository.
- `CLAUDE.md` (90 lines) and `AGENTS.md` (259 lines) are near-duplicate "auto-generated from all feature plans" outputs whose Active Technologies and Recent Changes blocks are stale.
- `docs/development.md` describes the Spec Kit workflow.
- `openspec/config.yaml` still points at the constitution inside `.specify/`.

OpenSpec itself is not provided by the dev shell either. Contributors run whatever version they installed: the flake's nixpkgs has 1.3.0, the maintainer runs 1.11.0, and upstream is at 2.2.0. Under 2.2.0's strict validation, the current `release-governance` main spec fails, because three requirements exceed the 500-character limit.

## What Changes

- **OpenSpec comes from the flake, at the latest release**: the dev shell provides OpenSpec from the upstream flake, pinned to `v2.2.0`. OpenSpec 2.x is skills-only: the `/opsx:*` commands become `/openspec-*` skills, plus an `/openspec` router. Skills are installed **globally** per machine (`openspec init --tools claude,codex` inside `nix develop`), so no generated OpenSpec agent files live in the repository.
- **`release-governance` spec restructured for OpenSpec 2.x**: the three over-long requirements are split into shorter requirements with the same behavior, so the spec passes `openspec validate --strict`. The non-releasing CHANGELOG rule is also corrected to what was implemented: such change sets may not add a release section, but header text may change. The old wording ("SHALL be unchanged") was stricter than the code and contradicted the redesign's design D8.
- **Constitution** moves from `.specify/memory/constitution.md` to `docs/constitution.md` and is amended 1.6.0 → 1.6.1. This is a clarification: Spec Kit artifact names become OpenSpec ones. No principle changes.
- **`openspec/config.yaml`** gains the remaining rules:
  - design: Constitution Check, decisions with alternatives
  - specs: stable requirement titles as identifiers
  - tasks: VM scenario or recorded exemption, gates, archive in the PR, `prepare`

  Its context points at `docs/constitution.md` and the dev shell.
- **Spec Kit tooling retired**: `.specify/` (39 files), the 14 tracked `.claude/skills/speckit-*` skills, and the accidentally tracked `.claude/scheduled_tasks.lock` are deleted.
- **One agent-instructions file**: `AGENTS.md` becomes canonical and hand-maintained, and keeps the Verification Harness Playbook. `CLAUDE.md` becomes a single `@AGENTS.md` import.
- **E2E scenario rule scoped to host-visible behavior**: AGENTS.md "Mandatory E2E Scenario Authoring" is aligned with constitution §10.
- **`docs/development.md`**: the "Spec-Driven Development" section is rewritten for OpenSpec: dev shell, skill setup, change lifecycle, and `specs/0NN-*` (frozen history) versus `openspec/specs/` (current truth).

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `release-governance`: three requirements are split to satisfy OpenSpec 2.x's length limit. The non-releasing CHANGELOG rule is corrected to match the implemented behavior (header edits allowed; no new release section). No other behavior changes.

## Impact

- **Deleted**: `.specify/**`, `.claude/skills/speckit-*/**`, `.claude/scheduled_tasks.lock`.
- **Moved and edited**: `.specify/memory/constitution.md` → `docs/constitution.md`.
- **Edited**:
  - `openspec/config.yaml`, `AGENTS.md`, `CLAUDE.md`, `docs/development.md`
  - `flake.nix` and `flake.lock` (new `openspec` input)
  - `tests/integration/test_release_governance_docs.rs`, which now checks AGENTS.md and `docs/development.md` and asserts that CLAUDE.md imports AGENTS.md
  - release-governance tests, if the corrected CHANGELOG scenarios lack coverage
- **Contributors**: enter `nix develop` for OpenSpec work and run `openspec init --tools claude,codex` once per machine. Existing 1.x project-local skill copies are migrated by `openspec update`.
- **Not touched**:
  - `specs/0NN-*`, which stays frozen history
  - test fixtures that use `.specify/...` as synthetic exempt paths
  - `src/`, so `core-ops-release`'s parsing of `openspec/changes/archive/*/proposal.md` is unchanged; that layout is the same in 2.2.0
- **Release governance**: no shipped input changes, so this merge is the non-releasing merge that completes `redesign-release-governance` task 7.3.

## Release

- Intent: none
