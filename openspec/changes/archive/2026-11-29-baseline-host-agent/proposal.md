# Proposal

## Why

core-ops has no OpenSpec baseline for its unattended host agent. This change establishes the `host-agent` capability baseline from Spec Kit feature `002-systemd-agent`, verified against the current code and tests, so later changes to the agent, its systemd units and its audit output can be expressed as deltas against what the code does today.

## What Changes

- Adds a `host-agent` capability spec describing current behavior: the `core-ops agent` subcommand and its configuration, its handling of uninitialized, detached and corrupt controller state, the single-run lock, the shipped `systemd/core-ops.service` and `systemd/core-ops.timer` units, the journald audit sink, the audit event JSON contract and the on-disk audit record files.
- No code changes.

## Capabilities

### New Capabilities
- `host-agent`: unattended operation of core-ops under systemd (the `agent` subcommand, the shipped service and timer units, the run lock) and the audit trail it and the other reconciling commands produce (journald audit events and audit record files).

### Modified Capabilities
- None.

## Impact

Documentation only. No code, CLI, file format or dependency changes.

## Release

- Intent: none
