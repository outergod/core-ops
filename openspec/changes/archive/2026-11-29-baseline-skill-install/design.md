# Design

## Context

The proposal gives the motivation. This baseline records what `core-ops skill` does today. Where the frozen Spec Kit history disagrees with the code, it follows this order: tests > code > later Spec Kit feature > earlier feature > docs/examples. Only feature 016 specifies this capability; 003 and 017 contribute nothing to it.

Sources read:

- Spec Kit: `specs/016-source-repository-layout/spec.md` (FR-019 to FR-022, SC-002, SC-006, User Story 2, Verification Guidance), `contracts/skill-cli.md`, `skill/SKILL.md`.
- Code: `src/cli/skill.rs` (embedded bundle, destinations, idempotent write, print stream), `src/cli/args.rs` (`SkillArgs`, `SkillOp`, `SkillInstallArgs`), `src/main.rs` (dispatch and exit code), `src/cli/init.rs` (confirmed it never references the skill).
- Tests: `tests/integration/test_skill_install.rs` (six contract tests), plus the unit tests in `src/cli/skill.rs`.
- Probes: the built binary run in temporary directories, to confirm the argument-conflict exit status (2), the unset-`HOME` error (exit 1), the refusal to overwrite changed files (exit 1) and the unwritable-destination error.

## Goals / Non-Goals

**Goals:** a verified description of the subcommand's modes, destinations, idempotence, error behavior and bundle identity.

**Non-Goals:** the correctness of the layout rules that `SKILL.md` teaches. That behavior is specified in `source-layout`, and the divergences are listed under D5.

## Decisions

### D1. The `--print` stream adds no separator after an entry
- **Spec says:** each entry is a header line `==> <relative-path> <==` followed by the entry's bytes, unchanged.
- **Alternative (contracts/skill-cli.md):** "followed by the entry's bytes and a trailing newline", with a possible future tar encoding.
- **Why:** `print_bundle` writes only the header and the raw bytes. The single `SKILL.md` happens to end in a newline. The test asserts the header prefix and a verbatim payload.

### D2. Exact exit statuses and messages are specified
- **Spec says:** argument conflict, a missing operation (`core-ops skill`) and an unexpected positional argument exit 2 (clap usage errors). The conflict message names the two flags in the order the operator gave them. `HOME` unset, changed installed file and I/O failure exit 1, each with the stated message.
- **Alternative (contract):** "non-zero on error", without fixed statuses.
- **Why:** all of these were confirmed by probe. Fixing them in the spec makes later changes to them deliberate.

### D3. A changed installed file is refused rather than overwritten
- **Spec says:** `skill bundle entry at <path> differs from the embedded bundle; remove or back up the existing file and re-run`, exit 1, file untouched.
- **Alternative (016 Verification Guidance):** "either writes byte-identical files or refuses with a clear diagnostic".
- **Why:** the code picks refusal (`install_to_refuses_to_clobber_diverged_content`). The spec states the branch the code takes.

### D4. Independence from `core-ops init` is specified as observable effects
- **Spec says:** the command works outside a source repository, touches nothing but its destination, and `init` never installs the skill.
- **Alternative (contract):** also forbids consulting `.specify/feature.json`.
- **Why:** `.specify/` is a retired Spec Kit artifact. The observable guarantee is that no file outside the destination is read for configuration or written. `test_skill_install_no_init_coupling` asserts the absence of `.specify`, `services`, `hosts` and `status.json`.

### D5. Bundle contents are specified by structure, not by correctness
- **Spec says:** a single embedded `SKILL.md` with front matter `name: core-ops-source-repo` and `layout-version: "1"`, its required topics, and the four walk-throughs.
- **Alternative (016 FR-022 and SC-002):** the bundle must state the layout rules correctly enough that an agent's output loads on its first attempt in 90% of trials.
- **Why:** SC-002 cannot be measured in tests and is recorded as process. The bundle text also disagrees with current loader behavior in several places, all documented in `source-layout` design D1, D2, D3, D6, D10 and D11:
  - It says Quadlet and systemd drop-ins deploy as separate files; non-socket drop-ins are merged into the unit.
  - It omits `.automount`.
  - It says `.`-prefixed service directories are rejected; they are ignored.
  - It gives an `orphan drop-in at ...` message; the actual message is `drop-in target does not exist: <unit>`.
  - It says services are processed in lexicographic order.
  - It lists `config/etc/<root>/` as rejected; the loader accepts it.
  - It promises source spans that the loader does not produce.
  - It omits the socket drop-in precedence rule and the rule that host config overlays must stay inside a base config root.

  Specifying the text as correct would describe something the code does not do, so correcting it is left to a follow-up change.

### D6. 016 FR-021 is scoped to this subcommand
- **Spec says:** `skill install` writes only under `.agents/skills/core-ops-source-repo/` and never under vendor directories.
- **Alternative (016 FR-021):** "user-facing paths produced by core-ops" in general.
- **Why:** `skill install` is the only part of core-ops that produces agent-skill paths. Widening the rule would claim behavior for unrelated commands.

### D7. `--global` does not validate `HOME`
- **Spec says:** `--global` writes to `$HOME/.agents/skills/core-ops-source-repo/` and fails only when `HOME` is unset. The spec makes no claim that the working directory is untouched for every `HOME` value.
- **Alternative (an earlier draft):** "SHALL NOT write under the working directory".
- **Why:** the code joins `HOME` as given, so an empty or relative `HOME` resolves against the working directory. The absolute guarantee would be false for those values; the scenario with a temporary absolute `HOME` remains specified, and the edge is raised as a reviewer concern.

## Risks / Trade-offs

- [The bundle's text has drifted from the loader (D5)] → Raised as a reviewer concern. A follow-up change should correct SKILL.md and add a test that cross-checks it against the loader.
- [Walk-through names refer to spec/016 example fixtures that spec/017 removed] → The names survive only as section titles inside SKILL.md, and the test asserts them. Renaming them is a bundle change for a later delta.

## Constitution Check

- Principle 10 (Tests Define the Contract): every requirement cites tests or code. This baseline documents existing behavior and changes no host-visible behavior, so it is exempt from the VM-backed scenario requirement.
- Principle 13 (Release Governance and Intent): `Intent: none`; documentation only, no shipped inputs change.
