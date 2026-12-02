# Proposal

## Why

core-ops treats the whole Quadlet directory as its own: every `.container`, `.volume`, `.network` or `.pod` there that the source repository does not declare is stopped and deleted (quadlet-artifacts/Quadlet directory ownership). On a host that core-ops takes over from another tool, or that also runs a few units deployed by other means, the first apply stops and deletes those units. core-ops cannot be introduced next to anything else, and the only safe migration is to first move every foreign unit out of the way.

The configuration side already works the way operators expect: core-ops owns whole `/etc/<config-root>` directories and nothing outside them (reconciliation/Managed config root derivation). The Quadlet side should follow the same model, with a directory core-ops owns and everything outside it left alone.

## What Changes

- core-ops writes and observes Quadlet files only in a **managed Quadlet root**, a subdirectory of the Quadlet generator's directory (default `/etc/containers/systemd/core-ops/`). Podman's rootful generator reads subdirectories recursively (verified with podman 5.6, 5.8 and 6.1), so units there run unchanged.
- Files outside the managed root are never stopped, rewritten or removed.
- core-ops still reads the generator's search paths for files that would interfere with a managed unit:
  - A foreign unit file with the same name **shadows** the managed one. The generator loads the foreign file and silently ignores the managed copy, so this must not pass unnoticed.
  - A foreign drop-in directory (`<name>.container.d/`) **modifies** a managed unit. The generator applies drop-ins by unit name across directories.
- **Adoption** moves a top-level file with the name of a desired artifact into the managed root. With identical contents this needs no restart. It happens automatically for files that the host's last-applied baseline shows an earlier core-ops release wrote, which is the upgrade path. For any other file, such as one set up by another tool, it happens only with the new `--adopt` flag of `plan` and `apply`. Same-named files elsewhere (`/run`, `/usr/share`, another tool's subdirectory) always block.
- Top-level files that an earlier release wrote but that are no longer desired are removed once, with their own reason in the plan.
- Native units keep the ownership marker in `/etc/systemd/system`, because systemd does not read subdirectories of unit directories. Config roots are unchanged.
- **BREAKING** (intent major): the default write location of Quadlet files and the ownership contract of the Quadlet directory change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `quadlet-artifacts`: "Quadlet directory placement", "Missing Quadlet directory fails" and "Quadlet directory ownership" move to the managed root. New requirements: "Quadlet interference scan", "Shadowed artifacts are blocked", "Foreign drop-ins are reported", "Adoption of top-level files" and "Leftovers of earlier releases".
- `host-agent`: "Agent Configuration" gets the new default Quadlet directory.
- `reconciliation`: "Managed ownership scope" names adoption and leftover removal as its only exceptions.
- `verification-harness`: structured actions use the managed root and accept `adopt`, and a step can expect a non-zero exit (`expected_exit_behavior: failure`).

## Impact

- `src/cli/args.rs` and the agent's `CORE_OPS_QUADLET_DIR` handling: default location.
- `src/io/quadlet.rs`, `src/io/observed.rs`: scan only the managed root; read-only scan of the generator search paths for shadowing files and drop-ins.
- `src/core/planner.rs`, `src/io/apply.rs`: adoption (write into the managed root, delete the top-level file), leftover removal, shadowing and drop-in reporting. New `--adopt` flag on `plan` and `apply`.
- Bundled skill, README, examples and VM fixtures that name `/etc/containers/systemd/<file>`.
- Every existing host: the first apply after upgrading adopts or reports the top-level files that earlier releases wrote.

## Release

- Intent: major
- Note: core-ops now owns only its managed Quadlet root (`/etc/containers/systemd/core-ops/` by default) and never touches Quadlet files outside it; files written by earlier releases are adopted into it.
