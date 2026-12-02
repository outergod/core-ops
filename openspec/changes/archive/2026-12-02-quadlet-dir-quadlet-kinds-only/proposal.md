# Proposal

## Why

The Quadlet directory scan accepts every supported unit extension except `.service`, so a `.socket`, `.timer`, `.target`, `.path`, `.mount` or `.automount` file left in `/etc/containers/systemd` becomes observed state. Observed objects are indexed by runtime unit name, so such a file collides with the real unit of the same name in `/etc/systemd/system`: the later one silently replaces the earlier in the diff.

Field report: a host had stray copies of `http.socket` and `https.socket` in its Quadlet directory, left there by an earlier configuration tool. The plan treated the stray copy as the observed state of the real socket, so whether the socket was planned as changed depended on which file won the index. No plan ever removed the stray files. The Quadlet generator ignores these files, so they have no runtime effect.

## What Changes

- The Quadlet directory scan observes only Quadlet inputs: `.container`, `.volume`, `.network` and `.pod`. Native unit files found there are skipped with the warning `native unit in quadlet directory: <file>`, the same way `.service` files are skipped today. core-ops never removes them.
- Planning fails with `duplicate observed unit: <unit>: <path> and <path>` when two files in the Quadlet directory map to the same runtime unit name, for example the same `.container` file name in two subdirectories. Before, one of them was dropped silently. Files in the systemd unit directory are not compared, so replacing a container with a native service of the same unit name still plans.
- Hosts that relied on core-ops removing a native unit file from the Quadlet directory must delete it by hand. core-ops never wrote native units there (quadlet-artifacts/Native unit placement), so only foreign files are affected.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `quadlet-artifacts`: "Quadlet directory ownership" covers only the four Quadlet input kinds; "Quadlet directory scan ignores unsupported files" adds the warning for native unit files; new "Observed unit names are unique".

## Impact

- `src/io/quadlet.rs`: `read_quadlet_dir_inner` skips native kinds with the new warning.
- `src/io/observed.rs` or `src/core/diff.rs`: detect duplicate runtime unit names in observed state before indexing.
- Tests: scan and planning tests. No CLI or file-format change.

## Release

- Intent: patch
- Note: Native unit files (`.socket`, `.timer` and others) in the Quadlet directory are no longer read as managed state, so they can no longer shadow the real unit of the same name; two Quadlet files with the same unit name now fail planning.
