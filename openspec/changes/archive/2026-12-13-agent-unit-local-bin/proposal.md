# Proposal

## Why

The shipped `systemd/core-ops.service` runs `ExecStart=/usr/bin/core-ops agent`, but the README, as required by distribution "README documents binary installation", installs the binary to `/usr/local/bin/core-ops`. On Fedora CoreOS `/usr` is read-only, so `/usr/local/bin` is the only place a manual install can go. A host set up by the documented steps runs a unit that cannot find its binary: every agent run fails with `status=203/EXEC` and nothing is reconciled. This was observed on a Fedora CoreOS host, where the agent stopped converging for three weeks after an OS update without any core-ops error. host-agent "Systemd Service Unit" and the README contradict each other.

## What Changes

- `systemd/core-ops.service`, and therefore the `core-ops.service` in every release bundle, runs `ExecStart=/usr/local/bin/core-ops agent`.
- host-agent "Systemd Service Unit" names `/usr/local/bin/core-ops agent`, matching the documented install path.
- Hosts that installed the binary to `/usr/bin` and copy the new unit must move the binary to `/usr/local/bin` or keep a drop-in that overrides `ExecStart=`. The README never documented `/usr/bin`, and on Fedora CoreOS it cannot be used.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-agent`: "Systemd Service Unit" changes the `ExecStart` path from `/usr/bin/core-ops` to `/usr/local/bin/core-ops`.

## Impact

- `systemd/core-ops.service` (shipped input, included in release bundles).
- `tests/integration/test_systemd_units.rs`: pin the full `ExecStart=` line and its agreement with the README install command.
- `src/cli/verification.rs`: the VM harness copies the shipped units to the guest; new accepted scenario `accepted-shipped-agent-unit` and fixture `agent-unit-history`.
- No change to the controller's behavior, the README or `core-ops.timer`.

## Release

- Intent: patch
- Note: The shipped `core-ops.service` now runs `/usr/local/bin/core-ops agent`, the install path the README documents, instead of `/usr/bin/core-ops`, which does not exist on Fedora CoreOS and made every agent run fail with `203/EXEC`.
