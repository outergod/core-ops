## Context

See proposal.md (Why). Constraints that shape the approach:

- `core-ops-release` relies on OpenSpec's on-disk conventions: changes archived under `openspec/changes/archive/<date>-<name>/` with a `proposal.md`, plus `skip_specs` in `.openspec.yaml`. Which OpenSpec version contributors run is therefore a correctness concern for release governance, not only a convenience.
- The flake's locked nixpkgs ships openspec 1.3.0, and current nixos-unstable lags at 2.0.0. Upstream's latest release is `v2.2.0`; its own flake builds cleanly on this system without `follows`. The maintainer previously ran 1.11.0.
- OpenSpec 2.x differences that matter here, all verified with a 2.2.0 build against a scratch copy of the repository:
  - It is skills-only (`/openspec-*` replaces `/opsx:*`) and installs skills globally by default (`~/.agents/skills/`, linked into `~/.claude/skills/`). Global `init` writes nothing into the repository and leaves `openspec/config.yaml` unchanged.
  - Archive layout (`openspec/changes/archive/<date>-<name>/`) and `skip_specs` are unchanged.
  - `validate --strict` fails requirements over 500 characters, and a MODIFIED block may not drop scenarios the main spec has.
- `tests/integration/test_release_governance_docs.rs` requires the release-flow snippets to appear in `CLAUDE.md`, `AGENTS.md` and `docs/development.md`.
- `/.claude/` and `/.codex/` are gitignored. Spec Kit's skills were force-added past that rule.

## Goals / Non-Goals

**Goals:**
- One source of OpenSpec (the dev shell) at a known version.
- One hand-maintained agent-instructions file.
- No Spec Kit residue outside the frozen `specs/0NN-*` history.

**Non-Goals:**
- CI enforcement of `openspec validate --strict` (a possible follow-up; CI has no OpenSpec today).
- Relocating load-bearing files out of `specs/` (a separate later change).
- Building the capability baseline (separate `baseline-*` changes).
- Rewriting the Verification Harness Playbook beyond the scope fix in D6.

## Decisions

### D1: Pin OpenSpec via the upstream flake at `v2.2.0`, without `follows`
Add the input `openspec.url = "github:Fission-AI/OpenSpec/v2.2.0"` and put `openspec.packages.${system}.default` in the dev shell's `packages`. Leave out `inputs.nixpkgs.follows`, so the package builds exactly as upstream tested it. The cost is one extra nixpkgs source in the lock.
- *Alternative: `nix flake update nixpkgs`.* Rejected: nixpkgs lags (2.0.0), and the update also moves every other dev-shell package as a side effect.
- *Alternative: stay on 1.11.0.* Rejected (user decision): use the latest release. Compatibility with `core-ops-release` was verified (see Context).
- **Upgrade discipline**: future OpenSpec bumps change the tag in `flake.nix`, then confirm that the archive layout is unchanged and that `openspec validate --all --strict` passes before merging.

### D2: Skills are installed globally; nothing generated is tracked
The dev shell is the supported way to get OpenSpec. Contributors run `openspec init --tools claude,codex` once per machine inside `nix develop`. Under 2.x's default global scope this installs the skills under `~` and leaves the repository untouched. Untracked 1.x copies (`.claude/skills/openspec-*`, `.claude/commands/opsx/`) are migrated by `openspec update`. `/.claude/` stays gitignored.
- *Alternative: project scope (`--scope project`, skills in `.agents/skills/`).* Rejected: it writes generated files into the repository, which would then need either an ignore rule or tracking.
- *Alternative: force-add generated files, as was done for speckit.* Rejected: they are a function of the OpenSpec version and would drift.

### D3: `AGENTS.md` is canonical; `CLAUDE.md` is `@AGENTS.md`
Codex reads `AGENTS.md`, and Claude Code expands `@path` imports in `CLAUDE.md`. AGENTS.md gets a hand-written stack summary in place of the per-feature Active Technologies list, drops Recent Changes and the `MANUAL ADDITIONS` markers (they existed only for Spec Kit's generator), fixes the Project Structure block (`changes/` is gone; `openspec/` and `docs/constitution.md` are added), and keeps the Release Governance section and the Verification Harness Playbook. The docs contract test changes accordingly: it checks AGENTS.md and `docs/development.md` for the snippets, and asserts that CLAUDE.md consists of the `@AGENTS.md` import.
- *Alternative: a `CLAUDE.md → AGENTS.md` symlink.* Rejected: it is less explicit in review, behaves inconsistently across platforms and tools, and leaves no room for Claude-specific additions.

### D4: Constitution amendment is a PATCH (1.6.0 → 1.6.1)
Its own governance classifies clarifications as PATCH. Term mapping:

| Spec Kit wording | OpenSpec wording |
|---|---|
| "Specifications, plans, and tasks MUST document…" | "Proposals, designs, and tasks MUST document…" (specs keep behavior only) |
| "recorded in the relevant plan or task" | "recorded in the change's design.md or tasks.md" |
| "verified during spec, plan, and task preparation" | "verified while preparing a change's proposal, design, and tasks" |

The leading Sync Impact Report comment (Spec Kit generator output that references `.specify/templates/plan-template.md`) is replaced by a one-line amendment note in the version footer.

### D5: `config.yaml` rules
The existing `rules.proposal` Release rule stays. Added:
- **design**: a "Constitution Check" section with one line per affected principle plus any exemption with justification (full text in `docs/constitution.md`), and Decisions recorded as decision / alternatives / rationale.
- **specs**: requirement titles are stable identifiers. Reference them in code and commits as `<capability>/<Requirement title>`, and change them only via RENAMED.
- **tasks**: always include tasks for an accepted VM scenario or a recorded exemption (only for host-visible behavior), `cargo test` plus clippy, `openspec archive` in the PR, and `core-ops-release prepare` followed by `validate`.

`context` points at `docs/constitution.md` and states that OpenSpec comes from the dev shell (`nix develop`). Rules stay at one or two lines each. The full set adds roughly 15 lines to the existing config.

### D6: E2E scenario rule follows constitution §10
"Every accepted feature and every regression fix must have a corresponding accepted scenario" becomes "every change to externally visible host behavior (systemd, Podman/Quadlet, mounts, filesystem state on a real host) and every regression fix in that behavior". Changes that do not touch host behavior record an explicit exemption in the change's `design.md` or `tasks.md`. This aligns the playbook with the constitution, which already says exactly that.

### D7: Delete Spec Kit tooling outright
`.specify/` templates, scripts and extensions are deleted rather than archived in-tree. Git history preserves them, and `specs/0NN-*` (the only artifacts they produced) stays.

### D8: Split the long `release-governance` requirements without moving scenarios
OpenSpec 2.x refuses a MODIFIED block that drops existing scenarios, so each of the three requirements keeps all its scenarios and loses only the text that becomes a new requirement:
- **Shipped inputs require a releasing change** → plus **Shipped inputs are an explicit allowlist**
- **CHANGELOG section is derived from archived changes** → plus **Non-releasing change sets add no CHANGELOG release section**
- **Master publishes a release when the version is new** → plus **Master validates each push as one change set**

The non-releasing CHANGELOG rule is corrected to what `check_changelog` enforces (`changelog_unexpected_section`; header edits pass). Verified: after a simulated archive with 2.2.0, the main spec passes `--strict` with 13 requirements and 35 scenarios.
- *Alternative: edit `openspec/specs/release-governance/spec.md` directly.* Rejected: a delta keeps the change reviewable and validated.

## Constitution Check

- **3 Simplicity**: removes a duplicated instruction file, 53 tooling files and a second workflow.
- **10 Tests define the contract**: the docs contract test is updated to the new layout. **VM-scenario exemption**: no host-visible behavior changes; this touches tooling and docs only.
- **11 Regenerability**: generated agent files are not tracked (D2), and the spec is corrected to match the code (D8).
- **13 Release governance**: `Intent: none`. No shipped input is touched (`flake.nix`, `flake.lock`, docs, `.specify/`, `.claude/` and `openspec/` are all non-shipped).

## Risks / Trade-offs

- [Contributors without Nix cannot get the supported OpenSpec] → accepted by decision. `docs/development.md` states the dev shell is required for OpenSpec work.
- [Global skills are shared by every project on a machine, including ones that expect another OpenSpec version] → accepted. Skills are refreshed by `openspec update`, and the CLI version comes from each project's own shell.
- [OpenSpec 2.x tightens validation further in later releases] → upgrade discipline in D1 (validate `--strict` before bumping the tag).
- [The upstream build stops working on a future nixpkgs] → the build is pinned through upstream's own lock, without `follows`.
- [Removing CLAUDE.md content loses something Claude Code relied on] → AGENTS.md is a superset after D3. The import keeps it all reachable.
