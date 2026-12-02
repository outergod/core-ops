## MODIFIED Requirements

### Requirement: Quadlet directory ownership
core-ops SHALL treat every file with a Quadlet input extension (`.container`, `.volume`, `.network` or `.pod`) anywhere under the Quadlet directory (recursively, skipping dot-directories) as observed managed state, so such a file absent from desired state is planned for removal. Apply resolves those files only at the top level of the Quadlet directory, so a stale file in a subdirectory makes apply fail with `missing workload: <file>`.

#### Scenario: Unknown container in the Quadlet directory
- **WHEN** `/etc/containers/systemd/legacy.container` exists and no selected service provides it
- **THEN** the plan stops `legacy.service` and removes `legacy.container`

#### Scenario: Stale container in a subdirectory
- **WHEN** `/etc/containers/systemd/sub/legacy.container` exists, no selected service provides it, and `core-ops apply` runs
- **THEN** apply fails with `missing workload: legacy.container` while resolving the stop target, before writing any desired file

#### Scenario: Stale volume in a subdirectory
- **WHEN** `/etc/containers/systemd/sub/old.volume` exists, no selected service provides it, and desired `alpha.container` is new
- **THEN** apply writes `alpha.container` and then fails with `missing workload: old.volume` at the delete step

### Requirement: Quadlet directory scan ignores unsupported files
When scanning the Quadlet directory, core-ops SHALL skip dotfiles and dot-directories silently and SHALL skip files with an unsupported or missing extension after logging the warning `unsupported quadlet extension: <ext>` (the file name when there is no extension). Native unit files (`.service`, `.socket`, `.timer`, `.target`, `.path`, `.mount`, `.automount`) SHALL be skipped after logging `native unit in quadlet directory: <file>`; they are neither observed nor removed.

#### Scenario: Unsupported file in the Quadlet directory
- **WHEN** the Quadlet directory contains `notes.txt` and `.keep`
- **THEN** neither file becomes observed state, and a warning is logged only for `notes.txt`

#### Scenario: Stray socket next to the real one
- **WHEN** `/etc/containers/systemd/http.socket` exists and the desired, marked `http.socket` in the systemd unit directory matches its host file
- **THEN** the plan has no action for `http.socket`, the stray file stays on disk, and `native unit in quadlet directory: http.socket` is logged

## ADDED Requirements

### Requirement: Observed unit names are unique
When two files observed in the Quadlet directory map to the same runtime unit name, planning SHALL fail with `duplicate observed unit: <unit>: <path> and <path>` before any side effect. Files in the systemd unit directory are not compared with them.

#### Scenario: Same container in two subdirectories
- **WHEN** `/etc/containers/systemd/a/app.container` and `/etc/containers/systemd/b/app.container` both exist
- **THEN** `core-ops plan` fails with `duplicate observed unit: app.service` naming both paths

#### Scenario: Native service next to a leftover container
- **WHEN** desired `app.service` exists in the systemd unit directory and `/etc/containers/systemd/app.container` is left over
- **THEN** planning does not fail, and the plan removes `app.container`
