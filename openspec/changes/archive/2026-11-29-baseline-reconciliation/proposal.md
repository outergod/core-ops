# Proposal

## Why

core-ops has no OpenSpec baseline for reconciliation. This change creates one from Spec Kit features 006-deterministic-reconcile and 014-config-restart-fidelity, plus reconciliation IDs from features 001, 002, 003, 007, 015 and 016, checked against the current code and tests. Later changes can then write deltas against what the planner, executor, retry loop and rollback path actually do.

## What Changes

- Adds a `reconciliation` capability spec that describes current behavior: the executable plan and deterministic plan, the three-way drift categories, dependency ordering and cycle rejection, restarts after config changes, the apply executor, bounded retry and convergence records, closed-world config roots and explicit config deletions, convergence after failed runs, the agent run lock, and rollback through retained snapshots anchored on resolved commits.
- Where the Spec Kit text and the code disagree, the spec follows the code. design.md records each case.
- No code changes.

## Capabilities

### New Capabilities

- `reconciliation`: how core-ops diffs, plans and applies desired state, including action ordering, restart decisions, retry and convergence, the run lock, idempotence, and rollback to retained revisions.

### Modified Capabilities

(none)

## Impact

Documentation only. No changes to code, CLI, file formats or dependencies.

## Release

- Intent: none
