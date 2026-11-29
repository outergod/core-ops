# Proposal

## Why

core-ops has no OpenSpec description of its VM verification harness (`core-ops-verify`). This change sets the OpenSpec baseline for the `verification-harness` capability. It is derived from Spec Kit features `008-e2e-verification-harness` and `009-serial-console-readiness` and checked against the current code and tests, so future changes have an accurate contract to modify.

## What Changes

- Adds a capability spec describing how `core-ops-verify` behaves today:
  - the `run` command: target selection, run modes, exit codes, JSON and human output, accepted-corpus runs and revision provenance
  - the scenario schema: profiles, policy overrides, timeouts, step types, structured core-ops actions and assertion types
  - outcome classification, timeout enforcement and the expected-outcome contract
  - artifact bundles, failure diagnostics, teardown, debug retention and pause-before-teardown
  - libvirt environment configuration and static networking
  - candidate generation, duplicate rejection and scenario-class coverage validation (`generate`, `validate`)
  - the release-gate environment identity check (`validate-environment`): inputs, comparisons, report and exit status
  - the serial-console readiness contract (`CORE_OPS_VERIFY_READY`): run identity binding, stale and malformed rejection, first-record-wins, the bounded readiness window, the opt-in ARP fallback and readiness evidence
- Where Spec Kit text and code disagree, the spec follows the code. `design.md` records each of these divergences.
- No code changes.

## Capabilities

### New Capabilities
- `verification-harness`: the `core-ops-verify` binary. Covers scenario schema and validation, VM-backed execution against disposable libvirt guests, outcome classification, artifact bundles, candidate generation and coverage reports, the environment identity check, and serial-console guest readiness.

### Modified Capabilities

## Impact

- Documentation only: adds `openspec/specs/verification-harness/spec.md` on archive.
- No changes to `src/`, tests, fixtures, workflows or any shipped input.
- `specs/LEDGER.md` maps every FR/SC of features 008 and 009 to a requirement in this spec, or gives the reason it has none.

## Release

- Intent: none
