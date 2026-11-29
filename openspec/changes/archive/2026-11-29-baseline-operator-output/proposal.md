# Proposal

## Why

core-ops has no OpenSpec capability spec for what operators and automation see from `plan`, `apply` and `explain`. The behavior was specified in Spec Kit feature 007-explainable-reconcile-interface, which is now frozen history and has drifted from the code in several places. Output requirements from features 001, 006, 010 and 014 are folded in as well. This change establishes the OpenSpec baseline for `operator-output` from these features, verified against the current code and tests, so later changes can modify it with deltas.

## What Changes

- Add the `operator-output` capability spec. It describes current behavior: the `--json` documents for plan, apply and explain, the human renderings (headers, revision context, grouping, markers, dependency trees, diff evidence, summaries), live apply streaming in terminal and non-terminal mode, explain output, the rollback plan preview and error diagnostics.
- Where Spec Kit text and code disagree, the spec follows the code. design.md records each divergence.
- No code, test or CLI changes.

## Capabilities

### New Capabilities
- `operator-output`: human and machine-readable output of `core-ops plan`, `apply` and `explain`, including JSON contracts, rendering rules, live apply progress and diagnostics.

### Modified Capabilities

None.

## Impact

Documentation only. Adds `openspec/specs/operator-output/spec.md` on archive. No shipped input changes, no API, CLI or file format changes.

## Release

- Intent: none
