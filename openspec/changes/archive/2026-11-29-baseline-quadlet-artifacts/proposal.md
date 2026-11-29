# Proposal

## Why

core-ops has no OpenSpec baseline for the artifact kinds it manages. This change establishes the `quadlet-artifacts` capability baseline from Spec Kit features `001-gitops-quadlet-controller` and `005-native-mount-management`, verified against the current code and tests, so later changes to artifact kinds, host placement and per-kind lifecycle can be written as deltas against what the code does today.

## What Changes

- Adds a `quadlet-artifacts` capability spec describing current behavior: the supported artifact kinds (Quadlet `container`, `volume`, `network`, `pod`; native `socket`, `timer`, `target`, `path`, `mount`, `automount`; socket drop-ins; config payloads), where each kind is placed on the host (`--quadlet-dir`, `--systemd-unit-dir`, absolute config destinations), runtime unit naming, the `# managed-by: core-ops` ownership marker and stale-unit discovery, per-kind create/change/remove lifecycle (including volumes and socket activation), per-kind runtime verification, `daemon-reload` handling, the no-enable/disable rule and the allowed set of plan mutation actions.
- Mount-specific semantics (`[X-CoreOps]`, mountpoint preparation, consumer dependencies, mount verification and removal) are specified separately in `mount-management`.
- No code changes.

## Capabilities

### New Capabilities
- `quadlet-artifacts`: the artifact kinds core-ops manages, how each kind is rendered and placed on the host, and the per-kind lifecycle and runtime-verification semantics applied when artifacts are created, changed or removed.

### Modified Capabilities
- None.

## Impact

Documentation only. No code, CLI, file format or dependency changes.

## Release

- Intent: none
