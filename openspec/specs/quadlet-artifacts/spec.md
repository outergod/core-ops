# quadlet-artifacts Specification

## Purpose

Defines which artifact kinds core-ops manages on a Fedora CoreOS host, where each kind is placed, how its runtime unit is named, and the lifecycle and runtime-verification semantics applied when an artifact is created, changed or removed.

## Requirements

### Requirement: Supported artifact kinds
core-ops SHALL manage exactly these artifact kinds, identified by file extension: Quadlet inputs `.container`, `.volume`, `.network`, `.pod`; native systemd units `.service`, `.socket`, `.timer`, `.target`, `.path`, `.mount`, `.automount`; socket drop-ins (`<name>.socket.d/<file>.conf`); and config payload files. A unit file whose stem ends in `@` is a template of its kind, handled as defined by `unit-activation`. Mount-specific semantics are defined by the `mount-management` capability.

#### Scenario: Mixed kinds converge in one apply
- **WHEN** the selected services contain `alpha.container`, `gamma.volume` and `beta.socket` and `core-ops apply` runs
- **THEN** all three artifacts are written to the host and the run converges

#### Scenario: Timer, target and path keep their kind
- **WHEN** desired state contains `backup.timer`, `readiness.target` and `inbox.path`
- **THEN** each is managed as a native systemd unit of its own kind rather than as a service

#### Scenario: Template quadlet is managed
- **WHEN** the selected services contain `site-build@.container` and `core-ops apply` runs
- **THEN** the file is written to the Quadlet directory as a container artifact and the run converges

#### Scenario: Native service keeps its kind
- **WHEN** desired state contains `cleanup.service` from a service's `systemd/` directory
- **THEN** it is managed as a native systemd unit, not as a Quadlet input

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

### Requirement: Native unit placement
core-ops SHALL write `.service`, `.socket`, `.timer`, `.target`, `.path`, `.mount` and `.automount` units and socket drop-ins into the systemd unit directory, never into the Quadlet directory. The directory is `--systemd-unit-dir` when given, else `CORE_OPS_SYSTEMD_UNIT_DIR`, else `/etc/systemd/system`.

#### Scenario: Socket goes to the systemd unit directory
- **WHEN** `beta.socket` is applied with `CORE_OPS_SYSTEMD_UNIT_DIR=/tmp/units`
- **THEN** the file is written as `/tmp/units/beta.socket` and not into the Quadlet directory

#### Scenario: Removal resolves the same directory
- **WHEN** a previously managed `backup.timer` is removed from desired state
- **THEN** its removal targets the systemd unit directory where it was written

#### Scenario: Native service removal
- **WHEN** a previously managed `cleanup.service` is removed from desired state and the operator keeps drop-ins in `cleanup.service.d/`
- **THEN** its removal deletes `cleanup.service` from the systemd unit directory and leaves `cleanup.service.d/` in place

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
core-ops SHALL write `.service`, `.socket`, `.timer`, `.target` and `.path` units with `# managed-by: core-ops` as the first line, unless the authored contents already contain that line.

#### Scenario: Marker injected on write
- **WHEN** an authored `backup.timer` without the marker is applied
- **THEN** the file on the host starts with `# managed-by: core-ops` followed by the authored contents

### Requirement: Stale native unit discovery
When reading observed state, core-ops SHALL consider a `.socket` in the systemd unit directory only if it carries the ownership marker, and a `.service`, `.timer`, `.target` or `.path` only if it is in desired state or carries the marker. Marked units absent from desired state SHALL be planned for removal; unmarked units not in desired state SHALL be ignored.

#### Scenario: Marked leftover is removed
- **WHEN** `backup.timer` containing `# managed-by: core-ops` exists in the unit directory but is no longer in desired state
- **THEN** the plan stops and removes `backup.timer`

#### Scenario: Unmarked operator unit is left alone
- **WHEN** `user-thing.timer` without the marker exists in the unit directory and is not in desired state
- **THEN** core-ops neither observes nor removes it

#### Scenario: Operator service is left alone
- **WHEN** `sshd-keygen.service` without the marker exists in the unit directory and is not in desired state
- **THEN** core-ops neither observes nor removes it

#### Scenario: Service file in the Quadlet directory
- **WHEN** `legacy.service` exists in the Quadlet directory
- **THEN** core-ops neither observes nor removes it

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

### Requirement: Quadlet directory scan ignores unsupported files
When scanning the Quadlet directory, core-ops SHALL skip dotfiles and dot-directories silently and SHALL skip files with an unsupported or missing extension after logging the warning `unsupported quadlet extension: <ext>` (the file name when there is no extension). Native unit files (`.service`, `.socket`, `.timer`, `.target`, `.path`, `.mount`, `.automount`) SHALL be skipped after logging `native unit in quadlet directory: <file>`; they are neither observed nor removed.

#### Scenario: Unsupported file in the Quadlet directory
- **WHEN** the Quadlet directory contains `notes.txt` and `.keep`
- **THEN** neither file becomes observed state, and a warning is logged only for `notes.txt`

#### Scenario: Stray socket next to the real one
- **WHEN** `/etc/containers/systemd/http.socket` exists and the desired, marked `http.socket` in the systemd unit directory matches its host file
- **THEN** the plan has no action for `http.socket`, the stray file stays on disk, and `native unit in quadlet directory: http.socket` is logged

### Requirement: Socket drop-in placement
core-ops SHALL write each socket drop-in as its own file `<unit-dir>/<socket>.socket.d/<file>.conf`. Only drop-in files whose names are in desired state, under a socket carrying the ownership marker, SHALL be observed. Other files in that directory, including drop-ins later removed from the source, SHALL be neither observed nor deleted.

#### Scenario: Unmanaged drop-in is ignored
- **WHEN** `alpha.socket.d/` holds `10-known.conf` from desired state and an operator-authored `20-unknown.conf`
- **THEN** observed state contains only `alpha.socket.d/10-known.conf`

#### Scenario: Drop-in removed from the source stays on the host
- **WHEN** `alpha.socket.d/10-listen.conf` was applied earlier and is no longer in desired state
- **THEN** the plan contains no action for it and the file stays on the host

### Requirement: Socket drop-in changes restart the socket
For a socket drop-in that is added or whose contents changed, core-ops SHALL write the drop-in file, run a daemon-reload and restart the owning `.socket` unit, following Socket start and restart sequence; the drop-in itself is never started or stopped.

#### Scenario: Drop-in changed
- **WHEN** the desired contents of `alpha.socket.d/10-listen.conf` differ from the file on the host
- **THEN** the plan rewrites the file, reloads systemd and restarts `alpha.socket`

#### Scenario: Drop-in changed while the service runs
- **WHEN** the desired contents of `alpha.socket.d/10-listen.conf` differ from the file on the host and `alpha.service` is active
- **THEN** the plan rewrites the file, reloads systemd, stops `alpha.service`, restarts `alpha.socket` and then starts `alpha.service`

### Requirement: Config payload placement
core-ops SHALL write each config payload verbatim to its absolute destination path, creating parent directories. Config payloads SHALL NOT trigger a daemon-reload or any unit start or stop of their own. Which files under `/etc/` core-ops owns and removes is defined by the managed config roots in reconciliation.

#### Scenario: New config payload
- **WHEN** desired state contains `/etc/whoami/whoami.toml` and `/etc/whoami/` does not exist
- **THEN** apply creates `/etc/whoami/` and writes the file with the payload's exact contents

#### Scenario: Changed config file alone
- **WHEN** only the contents of a managed config file change and no running unit consumes it
- **THEN** the plan contains only a write action for that file

### Requirement: Unit lifecycle on create
For a newly desired artifact, the plan SHALL write the file, run a daemon-reload and start the runtime unit, except that volumes, socket drop-ins, config payloads, socket-activated containers, templates, on-demand units and mounts with an automount companion get no start step of their own, and config payloads get no daemon-reload.

#### Scenario: New container
- **WHEN** `alpha.container` is added to desired state
- **THEN** the plan writes it, reloads systemd and starts `alpha.service`

#### Scenario: New template
- **WHEN** `site-build@.container` is added to desired state
- **THEN** the plan writes it and reloads systemd, and does not start `site-build@.service`

#### Scenario: New on-demand container
- **WHEN** `site-deploy.container` with `[X-CoreOps] Activation=on-demand` is added to desired state
- **THEN** the plan writes it and reloads systemd, and does not start `site-deploy.service`

### Requirement: Unit lifecycle on change
For an artifact whose desired contents differ from the host file, core-ops SHALL rewrite the file, run a daemon-reload and restart the runtime unit, with the same exceptions as on create. The running instances of a changed template are handled as defined by `unit-activation`; a running on-demand unit keeps its old definition until its next activation.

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
A container or native `.service` is socket-activated when a `.socket` with its stem is desired. The plan SHALL NOT start or stop `<stem>.service` for that unit's own create or removal, and SHALL restart `<stem>.service` once when that unit changes. When a socket is created and such a unit is desired, the plan SHALL also start `<stem>.service` after the socket start. The service also follows Socket start and restart sequence; a start both rules require is emitted once.

#### Scenario: Socket-activated container changes
- **WHEN** `app.socket` and `app.container` are desired and only `app.container` changed
- **THEN** the plan restarts `app.service` exactly once

#### Scenario: Socket created alongside its container
- **WHEN** `app.socket` and `app.container` are both new and `core-ops apply` runs
- **THEN** the plan starts `app.socket` and `app.service` with no start step of its own for `app.container`, and a runtime recovery start for `app.container` runs `systemctl start app.service` again

#### Scenario: Socket changes while its container's service is inactive
- **WHEN** `app.socket` changes, `app.container` is unchanged and `app.service` is inactive
- **THEN** the plan restarts `app.socket` and contains no start of `app.service`

#### Scenario: Socket created alongside its native service
- **WHEN** `echo.socket` and a native `echo.service` are both new and `core-ops apply` runs
- **THEN** the plan starts `echo.socket` and then `echo.service`, and starts `echo.service` only once

### Requirement: Runtime verification of units
Post-apply verification SHALL require the runtime unit of every desired `.container`, `.network`, `.pod`, `.service`, `.socket`, `.timer`, `.target` and `.path` artifact to be active, except for socket-activated services. Volumes follow Volume lifecycle and mounts follow `mount-management`. Socket drop-ins, config payloads and templates SHALL NOT be verified. A volume whose unit state was not observed, such as without `systemctl`, SHALL fail with `volume unit not found`.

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

#### Scenario: Whitespace around the assignment
- **WHEN** `http.socket` contains `Service = traefik.service`
- **THEN** `http.socket` is treated as activating `traefik.service`

### Requirement: Socket start and restart sequence
When a socket is created, or an existing socket's base unit changes or one of its drop-ins is added or changed, the plan SHALL start or restart that socket exactly once. If the service it activates, resolved as in Socket-activated service verification, was active before apply, the plan SHALL stop that service first and start it again afterwards. Otherwise the plan SHALL NOT start or stop that service on the socket's behalf, except as Socket-activated containers requires.

#### Scenario: Listen address changes while the service runs
- **WHEN** `traefik.socket` exists on the host, its desired `ListenStream=` changes from `8080` to `127.0.0.1:8080`, and `traefik.service` is active
- **THEN** apply stops `traefik.service`, restarts `traefik.socket` and starts `traefik.service`, and afterwards both are active and the socket listens on `127.0.0.1:8080`

#### Scenario: Listen address changes while the service is inactive
- **WHEN** `traefik.socket` exists on the host, its desired `ListenStream=` changes, and `traefik.service` is inactive
- **THEN** apply restarts `traefik.socket`, neither starts nor stops `traefik.service`, and `traefik.service` stays inactive until a connection activates it

#### Scenario: Failed service counts as not active
- **WHEN** `alpha.socket` changes and `alpha.service` is failed
- **THEN** the plan restarts `alpha.socket` and contains no stop or start of `alpha.service` on the socket's behalf

#### Scenario: Drop-in names the activated service
- **WHEN** `http.socket` changes, its desired drop-in `20-x.conf` sets `Service=traefik.service`, and `traefik.service` is active
- **THEN** the plan stops and starts `traefik.service` around the restart of `http.socket`, and contains no stop or start of `http.service`

#### Scenario: Base unit and drop-in change together
- **WHEN** both `alpha.socket` and `alpha.socket.d/10-listen.conf` differ from the host files
- **THEN** the plan restarts `alpha.socket` exactly once

#### Scenario: Socket added to a running service
- **WHEN** `app.socket` is newly added to desired state, `app.container` is unchanged and `app.service` is active
- **THEN** apply stops `app.service`, starts `app.socket` and starts `app.service` exactly once, and afterwards both are active

#### Scenario: Socket added while its service is inactive
- **WHEN** `job.socket` is newly added to desired state, no `job.container` is desired and `job.service` is inactive
- **THEN** the plan starts `job.socket` and contains no stop or start of `job.service`

#### Scenario: Socket and its drop-in added together
- **WHEN** `alpha.socket` and `alpha.socket.d/10-listen.conf` are both newly added to desired state
- **THEN** the plan starts or restarts `alpha.socket` exactly once

#### Scenario: Template socket names a shared service
- **WHEN** a drop-in under `app@.socket.d/` changes, `app@.socket` sets `Service=shared.service`, and `shared.service` is active
- **THEN** the plan contains no start, stop or restart of `app@.socket` or `shared.service`

### Requirement: Socket restart ordering
When the plan starts or restarts sockets under Socket start and restart sequence, each stop of a service those sockets activate SHALL precede those socket starts and restarts. Each start or restart of that service, whether from that sequence, from Socket-activated containers or from its container's own diff, SHALL be emitted once, after all diff actions and before config-driven restarts.

#### Scenario: Two sockets activate one running service
- **WHEN** `http.socket` and `https.socket` both activate the active `traefik.service` and both change
- **THEN** apply stops `traefik.service` before restarting either socket, restarts both sockets, and only then starts `traefik.service`, exactly once

#### Scenario: Container and socket change while the service runs
- **WHEN** `app.socket` and `app.container` both change and `app.service` is active
- **THEN** apply stops `app.service`, restarts `app.socket`, and then restarts `app.service` exactly once, with no start or restart of `app.service` before the socket restart

#### Scenario: Socket added while its changed container's service runs
- **WHEN** `app.socket` is newly added, `app.container` changes and `app.service` is active
- **THEN** apply stops `app.service`, starts `app.socket`, and then restarts `app.service` exactly once

#### Scenario: Container and socket change while the service is inactive
- **WHEN** `app.socket` and `app.container` both change and `app.service` is inactive
- **THEN** apply restarts `app.socket` before it restarts `app.service`, and restarts `app.service` exactly once

### Requirement: Socket service runtime state is observed
Observed state SHALL include the runtime state of the service each desired socket activates, resolved as in Socket-activated service verification, even when no managed artifact owns that service. A service that systemd reports as not found SHALL count as inactive, and a resolved name that is a template unit SHALL count as inactive without being queried. Observing a service this way SHALL NOT make it a managed artifact, a plan entry or a verification target.

#### Scenario: Socket activates an unmanaged service
- **WHEN** `http.socket` changes, its `Service=legacy.service` names a service that no managed artifact owns, and `legacy.service` is active
- **THEN** the plan stops `legacy.service`, restarts `http.socket` and starts `legacy.service`, and `legacy.service` has no plan entry and no verification result

#### Scenario: Activated service does not exist
- **WHEN** `echo.socket` sets no `Service=`, changes, and systemd reports `echo.service` as not found
- **THEN** `echo.service` counts as inactive and the plan restarts only `echo.socket`

#### Scenario: Activated service names a template
- **WHEN** `job.socket` changes and its `Service=` resolves to the template unit `job@.service`
- **THEN** core-ops does not query `job@.service`, counts it as inactive, and the plan restarts only `job.socket`

### Requirement: Accepting sockets activate no shared service
A socket whose `Accept=` resolves to true, across the base unit and its desired drop-ins with the last assignment winning, SHALL be started or restarted under Socket start and restart sequence without a stop or start of any service on its behalf. Its same-stem service SHALL NOT be observed as Socket service runtime state is observed describes.

#### Scenario: Accepting socket changes while a same-stem service runs
- **WHEN** `echo.socket` sets `Accept=yes`, changes, and an unrelated `echo.service` is active
- **THEN** the plan restarts only `echo.socket`, core-ops does not query `echo.service`, and the `echo.socket` entry has no `activated_service`

#### Scenario: Accept set in a drop-in
- **WHEN** `echo.socket` changes and its desired drop-in `10-accept.conf` sets `Accept=true`
- **THEN** the plan restarts only `echo.socket`

#### Scenario: Whitespace around the Accept assignment
- **WHEN** `echo.socket` changes and its desired drop-in sets `Accept = yes`
- **THEN** the plan restarts only `echo.socket`

### Requirement: Socket changes restart no dependents
A socket that is created or changed SHALL NOT make an object that depends on it restart under reconciliation Dependency-driven restart classification; Socket start and restart sequence alone decides what happens to the service the socket activates. A dependent that is otherwise unchanged SHALL stay no_op, and apply SHALL report no restart for it. Other dependencies of that object SHALL still trigger a restart.

#### Scenario: Socket changes while its service runs
- **WHEN** `app.socket` changes, the unchanged `app.container` names it in `Sockets=` and `After=`, and `app.service` is active
- **THEN** the `app.container` entry has action `no_op`, the plan summary counts one update and no restart, and apply reports no `restarted` event for `app.container`

#### Scenario: Socket changes while its service is inactive
- **WHEN** `app.socket` changes, the unchanged `app.container` names it in `Sockets=`, and `app.service` is inactive
- **THEN** the `app.container` entry has action `no_op` and apply reports no `restarted` event for it

#### Scenario: Socket added to an unchanged container
- **WHEN** `app.socket` is newly added and the unchanged `app.container` names it in `Wants=`
- **THEN** the `app.container` entry has action `no_op`

#### Scenario: Changed config still restarts the consumer
- **WHEN** `app.socket` and the config file `/etc/app/env` both change, and the unchanged `app.container` names both
- **THEN** the `app.container` entry has action `restart` with reason `restart required because /etc/app/env changed`

### Requirement: Observed unit names are unique
When two files observed in the Quadlet directory map to the same runtime unit name, planning SHALL fail with `duplicate observed unit: <unit>: <path> and <path>` before any side effect. Files in the systemd unit directory are not compared with them.

#### Scenario: Same container in two subdirectories
- **WHEN** `/etc/containers/systemd/a/app.container` and `/etc/containers/systemd/b/app.container` both exist
- **THEN** `core-ops plan` fails with `duplicate observed unit: app.service` naming both paths

#### Scenario: Native service next to a leftover container
- **WHEN** desired `app.service` exists in the systemd unit directory and `/etc/containers/systemd/app.container` is left over
- **THEN** planning does not fail, and the plan removes `app.container`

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
