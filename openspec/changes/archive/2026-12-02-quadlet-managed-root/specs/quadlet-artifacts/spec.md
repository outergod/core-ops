## MODIFIED Requirements

### Requirement: Quadlet directory placement
core-ops SHALL write the effective contents of `.container`, `.volume`, `.network` and `.pod` artifacts (after source-layout drop-in merging and, for mount consumers, the block appended by `mount-management`) into the Quadlet directory, the managed Quadlet root below the generator's directory. `plan`, `apply` and `explain` take it from `--quadlet-dir` (default `/etc/containers/systemd/core-ops`); `agent` uses `--quadlet-dir`, then `CORE_OPS_QUADLET_DIR`, then that default.

#### Scenario: Default Quadlet directory
- **WHEN** `core-ops apply` runs without `--quadlet-dir` and desired state contains `alpha.container`
- **THEN** the file is written as `/etc/containers/systemd/core-ops/alpha.container`

#### Scenario: Overridden Quadlet directory
- **WHEN** `core-ops apply --quadlet-dir /tmp/q` runs with `alpha.container` in desired state
- **THEN** the file is written as `/tmp/q/alpha.container`

### Requirement: Missing Quadlet directory fails
core-ops SHALL create the Quadlet directory when it writes the first file into it, and `plan` SHALL treat a missing Quadlet directory as empty. When the Quadlet directory's parent does not exist, `plan`, `apply`, `explain` and `agent` SHALL fail, once desired state has loaded, with an error containing `missing quadlet dir: <parent>`, before any artifact is written or any unit is started or stopped.

#### Scenario: Quadlet directory absent
- **WHEN** `core-ops plan --source-repo <repo> --host <host> --quadlet-dir /tmp/t/core-ops` runs, `/tmp/t` exists and `/tmp/t/core-ops` does not
- **THEN** the plan succeeds, classifies every desired Quadlet artifact `create`, and `/tmp/t/core-ops` still does not exist

#### Scenario: Generator directory absent
- **WHEN** `core-ops plan --source-repo <repo> --host <host> --quadlet-dir /nonexistent/core-ops` runs against a loadable source repository
- **THEN** the command fails with an error containing `missing quadlet dir: /nonexistent`

#### Scenario: Managed root created on first write
- **WHEN** `/etc/containers/systemd` exists without `core-ops/` and `core-ops apply` writes `alpha.container`
- **THEN** `/etc/containers/systemd/core-ops/alpha.container` exists afterwards

### Requirement: Quadlet directory ownership
core-ops SHALL treat every file with a Quadlet input extension (`.container`, `.volume`, `.network` or `.pod`) anywhere under the Quadlet directory (recursively, skipping dot-directories) as observed managed state, so such a file absent from desired state is planned for removal. Apply resolves observed files only at the top level of the Quadlet directory, so a stale file in a subdirectory makes apply fail with `missing workload: <file>`.

#### Scenario: Unknown container in the Quadlet directory
- **WHEN** `/etc/containers/systemd/core-ops/legacy.container` exists and no selected service provides it
- **THEN** the plan stops `legacy.service` and removes `legacy.container`

#### Scenario: Foreign container next to the Quadlet directory
- **WHEN** `/etc/containers/systemd/guest.container` exists, no selected service provides it, and the baseline does not list it
- **THEN** no plan action targets `guest.container` or `guest.service`

#### Scenario: Stale container in a subdirectory
- **WHEN** `/etc/containers/systemd/core-ops/sub/legacy.container` exists, no selected service provides it, and `core-ops apply` runs
- **THEN** apply fails with `missing workload: legacy.container` while resolving the stop target, before writing any desired file

#### Scenario: Stale volume in a subdirectory
- **WHEN** `/etc/containers/systemd/core-ops/sub/old.volume` exists, no selected service provides it, and desired `alpha.container` is new
- **THEN** apply writes `alpha.container` and then fails with `missing workload: old.volume` at the delete step

## ADDED Requirements

### Requirement: Quadlet interference scan
core-ops SHALL scan, read-only and recursively, the Quadlet directory's parent and, when that parent is `/etc/containers/systemd`, also `/run/containers/systemd` and `/usr/share/containers/systemd`, skipping the Quadlet directory, dot-directories and `users/`. A file with the name of a desired Quadlet artifact is a shadowing file. A directory `<artifact>.d/` for a desired artifact is a foreign drop-in directory.

#### Scenario: Scan stays within test directories
- **WHEN** `--quadlet-dir /tmp/t/core-ops` is given
- **THEN** only `/tmp/t` is scanned for interference

### Requirement: Shadowed artifacts are blocked
A desired Quadlet artifact with a shadowing file that is not adopted SHALL be classified `blocked` with the cause `shadowed by <path>`, ending in `; rerun with --adopt` when the run lacks `--adopt` and the flag would make the file adoptable.

#### Scenario: Unit in another tool's directory
- **WHEN** `alpha.container` is desired and `/etc/containers/systemd/other-tool/alpha.container` exists
- **THEN** `alpha.container` is classified `blocked` with the cause `shadowed by /etc/containers/systemd/other-tool/alpha.container`, also with `--adopt`

#### Scenario: Foreign top-level file without the flag
- **WHEN** `alpha.container` is desired, `/etc/containers/systemd/alpha.container` exists, the baseline does not list it, and `plan` runs without `--adopt`
- **THEN** `alpha.container` is classified `blocked` with the cause ending in `; rerun with --adopt`

### Requirement: Foreign drop-ins are reported
The plan entry of a desired Quadlet artifact with a foreign drop-in directory SHALL carry the note `modified by drop-in <path>`. The drop-in SHALL NOT change the artifact's classification.

#### Scenario: Operator drop-in next to the Quadlet directory
- **WHEN** `alpha.container` is desired and unchanged and `/etc/containers/systemd/alpha.container.d/` exists
- **THEN** `alpha.container` stays `no_op` and its entry carries the note naming that directory

### Requirement: Adoption of top-level files
A shadowing file directly in the Quadlet directory's parent SHALL be adopted when the last-applied baseline lists its file name or the run has `--adopt`, which `plan` and `apply` accept and `agent` never sets. Adoption SHALL write the desired file into the Quadlet directory, delete the shadowing file and reload systemd. With equal contents the artifact is classified `update` with reason `adopted from <path>` and not restarted; otherwise the change lifecycle applies as well.

#### Scenario: File written by an earlier release
- **WHEN** the baseline lists `alpha.container`, `/etc/containers/systemd/alpha.container` equals the desired contents, and `core-ops apply` runs without `--adopt`
- **THEN** apply writes `/etc/containers/systemd/core-ops/alpha.container`, deletes the top-level file, reloads systemd, and does not restart `alpha.service`

#### Scenario: File from another tool with the flag
- **WHEN** `/etc/containers/systemd/alpha.container` differs from the desired contents, the baseline does not list it, and `core-ops apply --adopt` runs
- **THEN** the desired file is written into the Quadlet directory, the top-level file is deleted, systemd is reloaded and `alpha.service` is restarted

### Requirement: Leftovers of earlier releases
A Quadlet input file directly in the Quadlet directory's parent that is not desired but whose file name the last-applied baseline lists SHALL be removed with the removal lifecycle and the reason `left by an earlier core-ops release`. Without a baseline entry, such a file SHALL be left untouched.

#### Scenario: Dropped service from before the upgrade
- **WHEN** the baseline lists `old.container`, no selected service provides it, and `/etc/containers/systemd/old.container` exists
- **THEN** the plan stops `old.service`, deletes the file and reloads systemd, with the reason naming an earlier core-ops release

#### Scenario: Both copies after an interrupted adoption
- **WHEN** the baseline lists `old.container`, no selected service provides it, and both `/etc/containers/systemd/old.container` and `/etc/containers/systemd/core-ops/old.container` exist
- **THEN** the plan stops `old.service` and deletes both files, so the top-level copy cannot bring the unit back once the baseline no longer lists it
