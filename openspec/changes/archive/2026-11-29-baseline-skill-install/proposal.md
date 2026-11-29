# Proposal

## Why

core-ops has no OpenSpec baseline for the `core-ops skill` subcommand or the skill bundle it emits. This change sets that baseline for `skill-install`. It draws on Spec Kit features 003-layered-overrides, 016-source-repository-layout and 017-real-world-validation and checks each claim against `src/` and `tests/`. Future changes to the subcommand or the bundle can then be written as deltas against verified current behavior.

## What Changes

- Adds a `skill-install` capability spec that records current behavior: `core-ops skill install` and its default, `--global` and `--print` modes; the vendor-neutral `.agents/skills/core-ops-source-repo/` destination; idempotent install and refusal to overwrite changed files; the `--print` stream format; independence from `core-ops init`; and the contents of the embedded bundle.
- No code changes.

## Capabilities

### New Capabilities

- `skill-install`: the `core-ops skill` subcommand, which installs or prints the `core-ops-source-repo` agent skill bundle embedded in the binary.

### Modified Capabilities

None.

## Impact

Documentation only. No changes to code, CLI, file formats or release artifacts.

## Release

- Intent: none
