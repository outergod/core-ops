# Proposal

## Why

core-ops has no OpenSpec baseline for its persisted controller state. This change creates one from Spec Kit features `004-reconcile-provenance` and `015-controller-state-lifecycle`, checked against the code and tests. It also covers the init'd versus stateless (`--source-repo`) split that `017-real-world-validation` added. Later changes can then modify controller-state behavior through spec deltas instead of the frozen `specs/0NN-*` history.

## What Changes

- Adds the `controller-state` capability spec. It describes current behavior of the status snapshot (`status.json`) and its schema, controller/desired-state/reconciliation provenance, atomic writes and validity checks, the `init` command, the lifecycle states (Uninitialized, Corrupt, Initialized, Reconciling, Converged, Diverged, Detached), Detached mode, the `status` command, and the init'd versus stateless modes.
- Where Spec Kit text and the code disagree, the spec follows the code. `design.md` records each divergence.
- No code changes.

## Capabilities

### New Capabilities
- `controller-state`: persisted controller state and provenance, the controller lifecycle and Detached mode, the `init` and `status` commands, and the init'd versus stateless (`--source-repo`) modes.

### Modified Capabilities
<!-- none -->

## Impact

Documentation only. No source, test, CLI, or file-format changes.

## Release

- Intent: none
