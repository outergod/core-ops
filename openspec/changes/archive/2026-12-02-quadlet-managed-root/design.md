# Design

## Context

See proposal.md (Why). Facts this design relies on, checked with `quadlet -dryrun` and `QUADLET_UNIT_DIRS` on podman 5.6.2, 5.8.7 and 6.1.3 (rootful mode):

- **Subdirectories**: the generator reads unit files in subdirectories of a search path recursively. References between units resolve by name across directories (a container in one directory can use `Network=net.network` from another).
- **Duplicate names**: when a file name exists at the top level and in a subdirectory, the generator loads the top-level file and never loads the other. Nothing is logged.
- **Drop-ins**: `<name>.<kind>.d/*.conf` applies to the unit of that name wherever either lives. A top-level drop-in directory modifies a unit in a subdirectory, and the reverse.
- **Search paths** (rootful): `/run/containers/systemd/`, `/etc/containers/systemd/`, `/usr/share/containers/systemd/`, earlier ones taking precedence. The `users/` subdirectory of `/etc/containers/systemd/` is reserved for rootless units.

core-ops today:
- `--quadlet-dir` (default `/etc/containers/systemd`) is both the write location and the observed scope. It is scanned recursively, and removal resolves only top-level files (quadlet-artifacts/Quadlet directory ownership).
- Drop-ins from the source layout are merged into the base file, so core-ops writes no `.d` directories into the Quadlet directory.
- Native units are told apart by the `# managed-by: core-ops` marker.
- Config roots are closed-world directories derived from desired destinations.
- The last-applied baseline exists only in init'd mode, keyed by unit file name (reconciliation/Last-applied baseline, Normalized snapshots). `plan --source-repo` uses none.

This change builds on `quadlet-dir-quadlet-kinds-only`, which limits the Quadlet directory scan to Quadlet inputs. Its delta of "Quadlet directory ownership" is restated here with that limit included.

## Goals / Non-Goals

**Goals:**
- core-ops never stops, rewrites or removes a Quadlet file it does not own.
- Nothing outside the managed root can silently change what a managed unit runs.
- Hosts managed by earlier releases move to the managed root without operator action, and hosts set up by other tools move with one `--adopt` run. Units whose contents are unchanged are not restarted.

**Non-Goals:**
- **Per-file exclusion markers.** Ownership by directory replaces them for Quadlet files, as config roots already do for configuration.
- **A managed directory for native units.** systemd does not read subdirectories of `/etc/systemd/system`. `/usr/local/lib/systemd/system` is in the unit search path, but `/etc` shadows it and enablement links live in `/etc` anyway. The ownership marker stays.
- **Exclusions inside config roots.** A config root is a directory core-ops owns. Files an application writes at runtime belong in a directory that is not a config root (most applications have a config-directory setting for this).
- **Fixing the top-level-only removal of subdirectory files** inside the managed root. Unchanged here.

## Decisions

### D1. `--quadlet-dir` names the managed root
The Quadlet directory of the specs becomes the managed root. `--quadlet-dir` and `CORE_OPS_QUADLET_DIR` keep naming it, and the default becomes `/etc/containers/systemd/core-ops`. Every requirement that speaks of "the Quadlet directory" now means the managed root, and its ownership rules apply inside it unchanged.
- *Alternative*: keep `--quadlet-dir` as the generator directory and add a fixed subdirectory. Rejected: two settings for one concept, and tests and fixtures that pass `--quadlet-dir` keep working when the flag names the managed root.
- *Name*: `core-ops` (not `users`, which the generator reserves).
- *Missing directory*: core-ops creates the managed root when writing into it, as file writes already create parent directories. Only a missing **parent** fails, with `missing quadlet dir: <parent>`: without the generator directory there is no Quadlet setup to join. `plan` treats a missing managed root as empty.

### D2. Interference scan
Scan roots:
- the managed root's parent;
- when that parent is `/etc/containers/systemd`, also `/run/containers/systemd` and `/usr/share/containers/systemd`.

Each root is scanned recursively, skipping the managed root, dot-directories and `users/`. Deriving the roots from the parent keeps tests that point `--quadlet-dir` at a temporary directory hermetic. The scan is read-only and finds:
- **Shadowing files**: a file with the name of a desired Quadlet artifact. If it is adoptable (D3), it is adopted. Otherwise the artifact is classified `blocked` with the cause `shadowed by <path>`, plus `; rerun with --adopt` when `--adopt` would make it adoptable.
- **Foreign drop-ins**: a `<name>.<kind>.d/` directory for a desired artifact. The plan entry carries the note `modified by drop-in <path>`. It is not blocked, because operators use drop-ins on purpose.

### D3. Adoption (decided: baseline-scoped automatic, otherwise `--adopt`)
A shadowing file is **adoptable** only when it lies directly in the managed root's parent, and either:
- the last-applied baseline lists an object with its file name, meaning an earlier core-ops release wrote it there; or
- `plan`/`apply` runs with `--adopt`.

Files in `/run`, `/usr/share` or another subdirectory are never adoptable (`/run` is transient, `/usr` is read-only on Fedora CoreOS, and other subdirectories belong to other tools), so they always block.

Adopting writes the desired file into the managed root, deletes the shadowing file and reloads systemd. These are the existing mutations "write a managed file" and "delete a managed file", so the supported mutation set does not change.
- **Equal contents**: the artifact is classified `update` with the reason `adopted from <path>`, and its runtime unit is not restarted. The generated unit only changes its `SourcePath=`.
- **Different contents**: the artifact follows the normal change lifecycle (restart and so on), and the reason names both the adoption and the content change.

The agent never passes `--adopt`, so foreign files are only taken over when an operator asks. `plan --source-repo` has no baseline (reconciliation/Last-applied baseline), so stateless hosts always need `--adopt`.
- *Alternative*: automatic adoption of any top-level file. Rejected: a foreign file that happens to share a name would be taken over silently.
- *Alternative*: `--adopt` only. Rejected: every host upgrading from an earlier release would stall under the agent until an operator ran it.

### D4. Shadowing outside the top level always blocks (decided)
See D3. A unit in another tool's directory that shares a name with a managed artifact is a conflict for the operator to resolve.

### D5. Leftovers of earlier releases are removed once (decided)
A Quadlet input directly in the managed root's parent that is not desired, but whose file name the last-applied baseline lists, was written by an earlier release and is no longer wanted. It is removed with the normal removal lifecycle (stop, delete, reload) and the reason `left by an earlier core-ops release`. Without a baseline entry, such a file is foreign and untouched.

### D6. Ownership scope
reconciliation/Managed ownership scope says a plan never touches a host file outside observed managed state. Adoption (D3) and leftover removal (D5) are the only exceptions, and both are named there.

## Risks / Trade-offs

- [A foreign drop-in silently changes a managed unit] → Reported per entry (D2). Blocking would break deliberate operator overrides.
- [The baseline lists a name that the operator later replaced with a foreign file of the same name] → That file is adopted or removed as core-ops's own. The window is the time between the last apply with an earlier release and the upgrade. Accepted, and the plan names the reason.
- [Generator behavior changes in a future podman] → The VM scenario asserts subdirectory loading, top-level precedence and cross-directory drop-ins, so a regression surfaces in the release gate.
- [Agent blocked by a shadowing file it may not adopt] → `blocked` stops retries and names the file. The operator runs `apply --adopt` once or removes the file.

## Migration Plan

- **Hosts managed by an earlier release (init'd mode)**: the first apply after the upgrade adopts every top-level managed file into `core-ops/`, reloads systemd once, removes leftovers recorded in the baseline, and restarts nothing whose contents are unchanged.
- **Hosts set up by another tool**: run `core-ops plan --adopt` and review that every same-named top-level file shows `adopted from <path>`, with no restart where contents match. Then run `core-ops apply --adopt` once. Foreign units with other names stay untouched.
- **Rollback**: an earlier release would treat `core-ops/` as a stale subdirectory and fail with `missing workload`. Rolling back the binary requires moving the files back to the top level by hand.

## Constitution Check

- **2 Declarative state is truth**: ownership follows the managed root, as config roots follow desired destinations.
- **4 Explicit effects and failure**: shadowing blocks with the shadowing path, and adoption and leftover removal carry their own reasons.
- **6 Open standards**: relies only on the generator's documented search paths and its verified subdirectory behavior.
- **7 Observability**: foreign drop-ins that modify managed units are reported.
- **8 Safe defaults**: nothing outside the managed root is stopped or removed, except files the baseline proves core-ops wrote or that the operator adopts with `--adopt`.
- **9 Conservative public evolution**: the default write location and the ownership contract change, so major. Upgrading needs no source change. The binary rollback limitation is documented in the migration plan.
