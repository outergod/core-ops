# Proposal

## Why

`core-ops plan` exits 0 whether or not the host needs changes, so a script or an operator checking "would apply change anything?" has to parse the plan. That check matters most when core-ops takes over a host that another tool configured: the goal is a first apply that changes nothing, and it should be verifiable with one command per host, in CI and in runbooks.

## What Changes

- New flag `core-ops plan --detailed-exitcode`. With it, a successful plan exits 0 when nothing would change and 3 when the plan has any entry classified other than `no_op` or `skipped`, which includes `blocked` entries. Errors keep status 1 and command-line usage errors keep status 2.
- Without the flag, `plan` keeps exiting 0 on success. This existing behavior becomes an explicit requirement.
- The flag works in human, `-v` and `--json` modes, and in init'd and stateless (`--source-repo`) modes. Output is unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `operator-output`: new requirement "Plan exit status".

## Impact

- `src/cli/args.rs`: the flag on `PlanArgs`.
- `src/cli/plan.rs` and `src/main.rs`: map the plan summary to the exit status after printing.
- Tests: CLI tests for each status. No change to plan JSON or human output.

## Release

- Intent: minor
- Note: `core-ops plan --detailed-exitcode` exits 3 when applying would change anything (including blocked entries) and 0 when the host already matches.
