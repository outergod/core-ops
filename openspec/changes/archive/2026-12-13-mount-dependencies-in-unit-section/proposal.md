# Proposal

## Why

core-ops appends the generated mount dependency of a consumer as `RequiresMountsFor=` under a `[Service]` section. systemd accepts `RequiresMountsFor=` only in `[Unit]`, so it logs `Unknown key 'RequiresMountsFor' in section [Service], ignoring` for every consumer on every daemon reload, and drops the path dependency. Observed with core-ops 4.1.0 on a Fedora CoreOS host for every container of the `immich` service and for a runner container. The mount still activates first only because the generated `After=`/`Requires=` on the mount units carry the ordering. Mounts that a consumer reaches only through a path, such as a parent mount of `Where=`, are not ordered at all. The requirement "Consumer dependency directives" prescribes the wrong section, and `docs/development.md` teaches the same mistake to authors.

## What Changes

- The generated block `# mount-dependencies: core-ops` puts `RequiresMountsFor=`, `After=` and `Requires=` in one `[Unit]` section. It no longer emits `[Service]`.
- Consumer artifacts deployed by an earlier version differ from the new rendering. The first apply after the upgrade updates them, which restarts every running mount consumer once.
- `docs/development.md` shows `RequiresMountsFor=` under `[Unit]` in its consumer example.
- Not included: core-ops still adds the dependency to every `.container` and `.pod` of a service that references a mount, not only to the artifact that names it. "Consumer dependency directives" specifies this on purpose; narrowing it would be a separate change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `mount-management`: "Consumer dependency directives" renders `RequiresMountsFor=` in `[Unit]` instead of `[Service]`, with all three directives in a single `[Unit]` section.

## Impact

- `src/core/unit.rs`: `apply_service_mount_dependencies` renders a single `[Unit]` section.
- Reference detection in `src/core/evaluate.rs` reads `RequiresMountsFor=` regardless of section, so artifacts deployed by older versions are still parsed correctly. No change needed there.
- Tests that pin the rendered block: `tests/integration/test_mount_reuse.rs`, `tests/integration/test_mount_contracts.rs`.
- `docs/development.md` consumer example.
- `tests/fixtures/verification/scenarios/accepted-mount-convergence-reboot.yaml`: assert that systemd applies the dependency, not only that the text is present.
- Hosts: one restart of each mount consumer on the first apply after upgrading.

## Release

- Intent: patch
- Note: Generated mount dependencies now place `RequiresMountsFor=` in `[Unit]`, where systemd honours it, instead of `[Service]`, where it was ignored with an "Unknown key" warning; mount consumers restart once on the first apply after upgrading.
