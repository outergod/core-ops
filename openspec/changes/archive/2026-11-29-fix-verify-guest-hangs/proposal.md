# Proposal

## Why

Two harness defects stall VM scenarios that are otherwise correct. Both surfaced while running `accepted-template-quadlet-lifecycle`:

- With a step timeout, `run_output_with_timeout` (`src/io/guest.rs`) pipes the SSH client's stdout and stderr but reads them only after the client exits. Once a step's output fills the pipe, the client blocks and the step runs into its timeout. A pipe holds 64 KiB by default but only 8 KiB once the user exceeds `fs.pipe-user-pages-soft`, which is common on a busy workstation. That is enough to stall a step that prints one `systemctl status`, and every `sudo journalctl -b` diagnostic collection.
- The guest boots an old base image, and Zincati applies an OS update and reboots the guest mid-scenario.

## What Changes

- The harness reads a guest command's stdout and stderr while waiting for it, so output size never delays completion. The timeout still kills a command that does not finish.
- The rendered Ignition config disables Zincati automatic updates on the guest.
- The `accepted-template-quadlet-lifecycle` scenario drops its own `systemctl mask --now zincati.service` workaround.

## Capabilities

### New Capabilities

### Modified Capabilities
- `verification-harness`: guest commands are not stalled by their output, and guests do not apply automatic OS updates.

## Impact

- Code: `src/io/guest.rs`. Templates: `infra/ignition/dhcp.bu.tpl`, `infra/ignition/static-ip.bu.tpl`.
- Fixture: `tests/fixtures/verification/scenarios/accepted-template-quadlet-lifecycle.yaml` (from `support-template-quadlets`).
- No CLI, file format or core-ops behavior change.

## Release

- Intent: patch
- Note: Fix `core-ops-verify` steps stalling on large command output, and disable automatic OS updates on verification guests so they no longer reboot mid-run.
