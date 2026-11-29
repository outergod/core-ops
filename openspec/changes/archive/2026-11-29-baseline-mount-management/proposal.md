# Proposal

## Why

core-ops has no OpenSpec baseline for native mount management. This change establishes the `mount-management` capability baseline from Spec Kit features `001-gitops-quadlet-controller` and `005-native-mount-management`, verified against the current code and tests, so later changes to managed mounts can be written as deltas against what the code does today.

## What Changes

- Adds a `mount-management` capability spec describing current behavior: native `.mount` artifacts carrying an `[X-CoreOps]` section as managed mount declarations, the allowed `[X-CoreOps]` fields and their layering, unit-name/`Where=` alignment and other mount validation, optional `.automount` companions for network-backed mounts, how a service's container and pod artifacts reference mounts and receive injected dependency directives, mountpoint preparation, mount-before-consumer activation, mount and automount verification outcomes, mount-aware run summaries and diagnostics, managed mount removal (consumer stop and busy-mount refusal) and stale managed mount discovery.
- Generic artifact placement and per-kind lifecycle are specified in `quadlet-artifacts`.
- No code changes.

## Capabilities

### New Capabilities
- `mount-management`: systemd mount and automount units as managed artifacts, their CoreOps metadata, their relationship to the services that consume them, mountpoint preparation, mount verification and mount removal.

### Modified Capabilities
- None.

## Impact

Documentation only. No code, CLI, file format or dependency changes.

## Release

- Intent: none
