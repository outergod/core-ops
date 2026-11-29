# quadlet-artifacts Specification

## Purpose

Defines which artifact kinds core-ops manages on a Fedora CoreOS host, where each kind is placed, how its runtime unit is named, and the lifecycle and runtime-verification semantics applied when an artifact is created, changed or removed.

## Requirements

### Requirement: Supported artifact kinds
core-ops SHALL manage exactly these artifact kinds, identified by file extension: Quadlet inputs `.container`, `.volume`, `.network`, `.pod`; native systemd units `.socket`, `.timer`, `.target`, `.path`, `.mount`, `.automount`; socket drop-ins (`<name>.socket.d/<file>.conf`); and config payload files. A unit file whose stem ends in `@` is a template of its kind, handled as defined by `unit-activation`. Mount-specific semantics are defined by the `mount-management` capability.

#### Scenario: Mixed kinds converge in one apply
- **WHEN** the selected services contain `alpha.container`, `gamma.volume` and `beta.socket` and `core-ops apply` runs
- **THEN** all three artifacts are written to the host and the run converges

#### Scenario: Timer, target and path keep their kind
- **WHEN** desired state contains `backup.timer`, `readiness.target` and `inbox.path`
- **THEN** each is managed as a native systemd unit of its own kind rather than as a service

#### Scenario: Template quadlet is managed
- **WHEN** the selected services contain `site-build@.container` and `core-ops apply` runs
- **THEN** the file is written to the Quadlet directory as a container artifact and the run converges

### Requirement: Quadlet directory placement
core-ops SHALL write the effective contents of `.container`, `.volume`, `.network` and `.pod` artifacts (after source-layout drop-in merging and, for mount consumers, the block appended by `mount-management`) into the system-level Quadlet directory. `plan`, `apply` and `explain` take it from `--quadlet-dir` (default `/etc/containers/systemd`); `agent` uses `--quadlet-dir`, then `CORE_OPS_QUADLET_DIR`, then `/etc/containers/systemd`.

#### Scenario: Default Quadlet directory
- **WHEN** `core-ops apply` runs without `--quadlet-dir` and desired state contains `alpha.container`
- **THEN** the file is written as `/etc/containers/systemd/alpha.container`

#### Scenario: Overridden Quadlet directory
- **WHEN** `core-ops apply --quadlet-dir /tmp/q` runs with `alpha.container` in desired state
- **THEN** the file is written as `/tmp/q/alpha.container`

### Requirement: Missing Quadlet directory fails
core-ops SHALL NOT create the Quadlet directory. When it does not exist, `plan`, `apply`, `explain` and `agent` SHALL fail, once desired state has loaded, with an error containing `missing quadlet dir: <path>`, before any artifact is written or any unit is started or stopped.

#### Scenario: Quadlet directory absent
- **WHEN** `core-ops plan --source-repo <repo> --host <host> --quadlet-dir /nonexistent` runs against a loadable source repository
- **THEN** the command fails with an error containing `missing quadlet dir: /nonexistent`

### Requirement: Native unit placement
core-ops SHALL write `.socket`, `.timer`, `.target`, `.path`, `.mount` and `.automount` units and socket drop-ins into the systemd unit directory, never into the Quadlet directory. The directory is `--systemd-unit-dir` when given, else `CORE_OPS_SYSTEMD_UNIT_DIR`, else `/etc/systemd/system`.

#### Scenario: Socket goes to the systemd unit directory
- **WHEN** `beta.socket` is applied with `CORE_OPS_SYSTEMD_UNIT_DIR=/tmp/units`
- **THEN** the file is written as `/tmp/units/beta.socket` and not into the Quadlet directory

#### Scenario: Removal resolves the same directory
- **WHEN** a previously managed `backup.timer` is removed from desired state
- **THEN** its removal targets the systemd unit directory where it was written

### Requirement: Runtime unit names
core-ops SHALL address each artifact's runtime unit by these rules: `<stem>.container` as `<stem>.service`, `<stem>.volume` as `<stem>-volume.service`, `<stem>.network` as `<stem>-network.service`, `<stem>.pod` as `<stem>-pod.service`; native unit files keep their own file name as the runtime unit name. For a template the suffix goes before the `@`, so `<p>@.volume` names the template unit `<p>-volume@.service`, with instances `<p>-volume@<instance>.service`.

#### Scenario: Quadlet runtime names
- **WHEN** core-ops starts or queries `alpha.container`, `gamma.volume`, `immich.network` and `pod.pod`
- **THEN** it addresses `alpha.service`, `gamma-volume.service`, `immich-network.service` and `pod-pod.service`

#### Scenario: Native runtime names
- **WHEN** core-ops starts or queries `beta.socket` or `backup.timer`
- **THEN** it addresses `beta.socket` or `backup.timer` respectively

#### Scenario: Template runtime names
- **WHEN** desired state contains `site-build@.container` and `backup@.timer`
- **THEN** their template units are `site-build@.service` and `backup@.timer`, and their instances have names such as `site-build@main.service` and `backup@daily.timer`

#### Scenario: Template volume and network runtime names
- **WHEN** desired state contains `cache@.volume` and `lan@.network`
- **THEN** their template units are `cache-volume@.service` and `lan-network@.service`, and an instance of the first is named such as `cache-volume@main.service`

### Requirement: Native unit ownership marker
core-ops SHALL write `.socket`, `.timer`, `.target` and `.path` units with `# managed-by: core-ops` as the first line, unless the authored contents already contain that line.

#### Scenario: Marker injected on write
- **WHEN** an authored `backup.timer` without the marker is applied
- **THEN** the file on the host starts with `# managed-by: core-ops` followed by the authored contents

### Requirement: Stale native unit discovery
When reading observed state, core-ops SHALL consider a `.socket` in the systemd unit directory only if it carries the ownership marker, and a `.timer`, `.target` or `.path` only if it is in desired state or carries the marker. Marked units absent from desired state SHALL be planned for removal; unmarked units not in desired state SHALL be ignored.

#### Scenario: Marked leftover is removed
- **WHEN** `backup.timer` containing `# managed-by: core-ops` exists in the unit directory but is no longer in desired state
- **THEN** the plan stops and removes `backup.timer`

#### Scenario: Unmarked operator unit is left alone
- **WHEN** `user-thing.timer` without the marker exists in the unit directory and is not in desired state
- **THEN** core-ops neither observes nor removes it

### Requirement: Quadlet directory ownership
core-ops SHALL treat every file with any of the ten supported unit extensions anywhere under the Quadlet directory (recursively, skipping dot-directories) as observed managed state, so such a file absent from desired state is planned for removal. Apply resolves those files only at the top level of the Quadlet directory, so a stale file in a subdirectory makes apply fail with `missing workload: <file>`.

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
When scanning the Quadlet directory, core-ops SHALL skip dotfiles and dot-directories silently and SHALL skip files with an unsupported or missing extension after logging the warning `unsupported quadlet extension: <ext>` (the file name when there is no extension).

#### Scenario: Unsupported file in the Quadlet directory
- **WHEN** the Quadlet directory contains `notes.txt` and `.keep`
- **THEN** neither file becomes observed state, and a warning is logged only for `notes.txt`

### Requirement: Socket drop-in placement
core-ops SHALL write each socket drop-in as its own file `<unit-dir>/<socket>.socket.d/<file>.conf`. Only drop-in files whose names are in desired state, under a socket carrying the ownership marker, SHALL be observed. Other files in that directory, including drop-ins later removed from the source, SHALL be neither observed nor deleted.

#### Scenario: Unmanaged drop-in is ignored
- **WHEN** `alpha.socket.d/` holds `10-known.conf` from desired state and an operator-authored `20-unknown.conf`
- **THEN** observed state contains only `alpha.socket.d/10-known.conf`

#### Scenario: Drop-in removed from the source stays on the host
- **WHEN** `alpha.socket.d/10-listen.conf` was applied earlier and is no longer in desired state
- **THEN** the plan contains no action for it and the file stays on the host

### Requirement: Socket drop-in changes restart the socket
For a socket drop-in that is added or whose contents changed, core-ops SHALL write the drop-in file, run a daemon-reload and restart the owning `.socket` unit; the drop-in itself is never started or stopped.

#### Scenario: Drop-in changed
- **WHEN** the desired contents of `alpha.socket.d/10-listen.conf` differ from the file on the host
- **THEN** the plan rewrites the file, reloads systemd and restarts `alpha.socket`

### Requirement: Config payload placement
core-ops SHALL write each config payload verbatim to its absolute destination path, creating parent directories. Config payloads SHALL NOT trigger a daemon-reload or any unit start or stop of their own. Which files under `/etc/` core-ops owns and removes is defined by the managed config roots in reconciliation.

#### Scenario: New config payload
- **WHEN** desired state contains `/etc/whoami/whoami.toml` and `/etc/whoami/` does not exist
- **THEN** apply creates `/etc/whoami/` and writes the file with the payload's exact contents

#### Scenario: Changed config file alone
- **WHEN** only the contents of a managed config file change and no running unit consumes it
- **THEN** the plan contains only a write action for that file

### Requirement: Unit lifecycle on create
For a newly desired artifact, the plan SHALL write the file, run a daemon-reload and start the runtime unit, except that volumes, socket drop-ins, config payloads, socket-activated containers, templates and mounts with an automount companion get no start step of their own, and config payloads get no daemon-reload.

#### Scenario: New container
- **WHEN** `alpha.container` is added to desired state
- **THEN** the plan writes it, reloads systemd and starts `alpha.service`

#### Scenario: New template
- **WHEN** `site-build@.container` is added to desired state
- **THEN** the plan writes it and reloads systemd, and does not start `site-build@.service`

### Requirement: Unit lifecycle on change
For an artifact whose desired contents differ from the host file, core-ops SHALL rewrite the file, run a daemon-reload and restart the runtime unit, with the same exceptions as on create. The running instances of a changed template are handled as defined by `unit-activation`.

#### Scenario: Changed container
- **WHEN** the desired contents of `alpha.container` differ from the file on the host
- **THEN** the plan rewrites it, reloads systemd and restarts `alpha.service`

#### Scenario: Changed template
- **WHEN** the desired contents of `site-build@.container` differ from the file on the host
- **THEN** the plan rewrites it and reloads systemd, and does not restart `site-build@.service`

### Requirement: Unit lifecycle on removal
For an artifact present on the host but absent from desired state, core-ops SHALL stop the runtime unit, delete the file and run a daemon-reload. Volumes, socket drop-ins, config payloads, socket-activated containers and templates are not stopped, and config payload removal runs no daemon-reload. In the Quadlet or systemd unit directory, every top-level entry named `<artifact>` or starting with `<artifact>.` is deleted; if none exists, apply SHALL fail with `missing workload: <target>`.

#### Scenario: Removed container
- **WHEN** `alpha.container` is on the host but no longer desired
- **THEN** the plan stops `alpha.service`, removes `alpha.container` and reloads systemd

#### Scenario: Removed socket with a drop-in directory
- **WHEN** a marked `old.socket` is no longer desired and `old.socket.d/` still exists in the systemd unit directory
- **THEN** apply stops `old.socket` and then fails with an I/O error (`Is a directory`) when it tries to delete `old.socket.d`

#### Scenario: Removed template
- **WHEN** `site-build@.container` is on the host but no longer desired
- **THEN** the plan removes `site-build@.container` and reloads systemd, stopping only its running instances as defined by `unit-activation` and never `site-build@.service`

### Requirement: Volume lifecycle
The plan steps for creating, changing or removing a `.volume` artifact SHALL only write, rewrite or delete the file and reload systemd, with no start, restart or stop of its runtime unit (a newly added volume is still started once by a runtime recovery start, see reconciliation). A volume SHALL pass runtime verification whenever its runtime unit can be queried, regardless of its state; a unit systemd reports as not found counts as inactive.

#### Scenario: Volume changed
- **WHEN** the desired contents of an existing `gamma.volume` differ from the host file
- **THEN** the plan rewrites it and reloads systemd but emits no restart for `gamma-volume.service`

#### Scenario: Volume removed
- **WHEN** `gamma.volume` is on the host but no longer desired
- **THEN** the plan deletes it and reloads systemd but emits no stop for `gamma-volume.service`

#### Scenario: Inactive volume verifies
- **WHEN** `gamma-volume.service` reports inactive after apply
- **THEN** verification of `gamma.volume` succeeds

### Requirement: Socket-activated containers
A container is socket-activated when a `.socket` with the same stem is in desired state. The plan SHALL NOT start or stop such a container's service for the container's own create or removal, and on a container change SHALL restart `<stem>.service` once. When a socket is created or changed and a same-stem container is desired, the plan SHALL also start `<stem>.service`.

#### Scenario: Socket-activated container changes
- **WHEN** `app.socket` and `app.container` are desired and only `app.container` changed
- **THEN** the plan restarts `app.service` exactly once

#### Scenario: Socket created alongside its container
- **WHEN** `app.socket` and `app.container` are both new and `core-ops apply` runs
- **THEN** the plan starts `app.socket` and `app.service` with no start step of its own for `app.container`, and a runtime recovery start for `app.container` runs `systemctl start app.service` again

### Requirement: Runtime verification of units
Post-apply verification SHALL require the runtime unit of every desired `.container`, `.network`, `.pod`, `.socket`, `.timer`, `.target` and `.path` artifact to be active, except for socket-activated services and templates. Volumes follow Volume lifecycle and mounts follow `mount-management`. Socket drop-ins, config payloads and templates SHALL NOT be verified. A volume whose unit state was not observed (for example because `systemctl` is unavailable) SHALL fail with `volume unit not found`.

#### Scenario: Inactive container
- **WHEN** `alpha.service` is inactive after apply and no socket activates it
- **THEN** verification fails for `alpha.container` with `unit not active: Inactive`

#### Scenario: Inactive socket
- **WHEN** `beta.socket` is inactive after apply
- **THEN** verification fails for `beta.socket` with `unit not active: Inactive`

#### Scenario: Template is not verified
- **WHEN** `site-build@.container` is desired and no instance of it is running after apply
- **THEN** verification records no result for `site-build@.container`, and the run can converge

### Requirement: Socket-activated service verification
core-ops SHALL accept an inactive service as verified when at least one `.socket` that activates it is active, and SHALL never accept a failed service. A socket activates the service named by the last `Service=` assignment across the base unit and its desired drop-ins in file-name order; with no assignment, or after an empty `Service=`, it activates `<socket-stem>.service`.

#### Scenario: Inactive service behind active socket
- **WHEN** `traefik.service` is inactive and `traefik.socket`, which activates it, is active
- **THEN** verification of the service succeeds

#### Scenario: Failed service behind active socket
- **WHEN** `traefik.service` is failed and its socket is active
- **THEN** verification of the service fails

#### Scenario: Drop-in overrides the activated service
- **WHEN** `http.socket` has `Service=a.service` and its drop-in `20-x.conf` sets `Service=b.service`
- **THEN** `http.socket` is treated as activating `b.service`

### Requirement: No unit enable or disable
core-ops SHALL NOT run `systemctl enable` or `systemctl disable` for any unit; boot-time enablement is expressed only through the artifact's own `[Install]` section.

#### Scenario: Apply never enables
- **WHEN** an apply writes, reloads, starts and stops units
- **THEN** no `systemctl enable` or `systemctl disable` invocation occurs
