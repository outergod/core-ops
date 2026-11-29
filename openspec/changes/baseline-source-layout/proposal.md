# Proposal

## Why

core-ops has no OpenSpec baseline for the shape of its desired-state source repository. This change sets that baseline for `source-layout`. It draws on Spec Kit features 003-layered-overrides, 016-source-repository-layout and 017-real-world-validation and checks each claim against `src/` and `tests/`. Future changes to the layout can then be written as deltas against verified current behavior.

## What Changes

- Adds a `source-layout` capability spec that records current behavior: the repository tree (`services/`, `hosts/`, the payload-kind directories `quadlet/`, `systemd/` and `config/`), `service.yaml` and `host.yaml`, identifier rules, host identity and service selection, host overlays and drop-in evaluation, config payload destinations, layout validation errors, the published `examples/` repositories and the legacy-layout migration script.
- No code changes.

## Capabilities

### New Capabilities

- `source-layout`: the on-disk shape of the desired-state source repository and how core-ops evaluates it into concrete desired state for one host. Includes the validation errors the loader raises.

### Modified Capabilities

None.

## Impact

Documentation only. No changes to code, CLI, file formats or release artifacts.

## Release

- Intent: none
