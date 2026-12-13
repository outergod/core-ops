# mount-management Specification

## Purpose

Defines how core-ops manages native systemd mount and automount units as first-class artifacts: the `[X-CoreOps]` metadata that marks a managed mount, its validation, how services consume mounts, mountpoint preparation, mount verification and mount removal.

## Requirements

### Requirement: Managed mount declaration
A `.mount` artifact SHALL be a managed mount declaration exactly when its effective contents contain an `[X-CoreOps]` section. Its identity is the unit stem. Its `[Mount]` section MUST define `What=`, `Where=` and `Type=`, else loading fails with `missing Mount <Key>= in managed mount artifact <unit>`. `Options=` is read as a comma-separated list. No separate mount file format exists.

#### Scenario: NFS mount declared in native form
- **WHEN** service `immich` provides `systemd/var-lib-immich-media.mount` with `What=`, `Where=/var/lib/immich/media`, `Type=nfs` and an `[X-CoreOps]` section
- **THEN** desired state contains a managed mount `var-lib-immich-media` targeting `/var/lib/immich/media`

#### Scenario: Required key missing
- **WHEN** a `.mount` with `[X-CoreOps]` lacks `Type=`
- **THEN** loading fails with `missing Mount Type= in managed mount artifact <unit>`

### Requirement: Mount artifacts without X-CoreOps
A `.mount` artifact without an `[X-CoreOps]` section SHALL be written, reloaded and started like other native units, but SHALL get no mountpoint preparation and no consumer dependency injection, and post-apply verification SHALL report it as failed (`mount declaration missing` once its unit is active).

#### Scenario: Plain mount fails verification
- **WHEN** `data.mount` without `[X-CoreOps]` is applied and its unit becomes active
- **THEN** verification of `data.mount` fails with `mount declaration missing`

### Requirement: Mount unit name matches Where
The unit name of a managed mount MUST equal its effective `Where=` path in systemd path-escaped form (leading and trailing `/` dropped, `/` as `-`, characters other than ASCII alphanumerics, `_`, `.` and `:` as `\xNN`) plus `.mount`. Otherwise loading SHALL fail with `mount unit name does not match Mount Where in <unit>: expected <name>`.

#### Scenario: Matching name
- **WHEN** `var-lib-immich-media.mount` declares `Where=/var/lib/immich/media`
- **THEN** the declaration loads

#### Scenario: Host override moves Where
- **WHEN** a host drop-in for `var-lib-immich-media.mount` sets `Where=/srv/immich/media`
- **THEN** loading for that host fails with `mount unit name does not match Mount Where`

### Requirement: Mount target path validity
The `Where=` of a managed mount MUST be absolute and MUST NOT contain `..`; otherwise validation SHALL fail with `invalid mount target path: <path>`.

#### Scenario: Relative target
- **WHEN** a managed mount has a `Where=` that does not start with `/`
- **THEN** validation fails with `invalid mount target path`

### Requirement: X-CoreOps metadata fields
`[X-CoreOps]` on a managed `.mount` SHALL accept only `CreateMountpoint`, a boolean (`1`, `yes`, `true`, `on` are true, case-insensitive; any other value is false) defaulting to true. `[X-CoreOps]` on an `.automount` SHALL accept no keys. Any other key SHALL fail loading with `unsupported X-CoreOps field in <unit>: <key>`.

#### Scenario: Removed field rejected
- **WHEN** a managed mount's `[X-CoreOps]` contains `Id=immich-media`
- **THEN** loading fails with `unsupported X-CoreOps field in var-lib-immich-media.mount: Id`

#### Scenario: Empty section accepted
- **WHEN** a `.mount` has an empty `[X-CoreOps]` section
- **THEN** it is a managed mount with `CreateMountpoint` true

### Requirement: X-CoreOps layering
core-ops SHALL evaluate `[X-CoreOps]` and `[Mount]` keys on the effective unit after the service's base drop-ins and then the host's drop-ins are applied in file-name order, with the last assignment of a key winning, and SHALL validate that merged result.

#### Scenario: Host drop-in disables mountpoint creation
- **WHEN** the base mount has `CreateMountpoint=true` and a host drop-in sets `[X-CoreOps]` `CreateMountpoint=false`
- **THEN** the effective declaration for that host has `CreateMountpoint` false

### Requirement: Host overrides of managed mounts
A host SHALL be able to override fields of a selected service's managed mount, other than `Where=`, through drop-ins under `hosts/<host>/<service>/systemd/<unit>.mount.d/`; hosts without such drop-ins get the service's base declaration.

#### Scenario: Per-host NFS source
- **WHEN** host `beta` has a drop-in setting `What=nas:/volume2/media` for `var-lib-immich-media.mount` and host `alpha` has none
- **THEN** `beta` gets source `nas:/volume2/media` and `alpha` keeps the base source, with the same target path on both

### Requirement: Deployed mount units retain X-CoreOps
core-ops SHALL write the effective authored contents of managed `.mount` and `.automount` units to the host unchanged, including the `[X-CoreOps]` section, and SHALL compare them with the host file by full contents, so a difference anywhere, including inside `[X-CoreOps]`, is a change.

#### Scenario: Only X-CoreOps differs
- **WHEN** the desired and on-host contents of a managed mount differ only inside `[X-CoreOps]`
- **THEN** the plan rewrites the mount unit

### Requirement: Network-backed classification
A managed mount SHALL be network-backed exactly when its `Type=` is one of `nfs`, `nfs4`, `cifs`, `smbfs`, `sshfs`, `glusterfs`, `ceph` or `cephfs`, compared case-insensitively.

#### Scenario: NFS is network-backed
- **WHEN** a managed mount declares `Type=nfs`
- **THEN** it is network-backed and may have an automount companion

### Requirement: Automount companion
An `.automount` artifact with the same stem as a managed mount SHALL enable automount for it. Its `[Automount]` `Where=` MUST equal the mount's `Where=` (else `automount Where does not match mount target: <a> != <b>`) and its name MUST match that path (else `automount unit name does not match Automount Where in <unit>: expected <name>`).

#### Scenario: Aligned companion
- **WHEN** `srv-immich-media.mount` (managed, `Type=nfs`) and `srv-immich-media.automount` with `Where=/srv/immich/media` are provided
- **THEN** the managed mount has automount enabled

### Requirement: Automount requires a network-backed mount
Validation SHALL fail with `automount requires network-backed mount declaration: <id>` when a managed mount that is not network-backed has an automount companion.

#### Scenario: Automount on a local disk
- **WHEN** a managed mount with `Type=xfs` has an `.automount` companion
- **THEN** validation fails with `automount requires network-backed mount declaration`

### Requirement: Orphan automount with X-CoreOps rejected
An `.automount` artifact that carries an `[X-CoreOps]` section but has no managed mount with the same stem SHALL fail loading with `managed automount artifact requires matching mount artifact: <stem>`. Without `[X-CoreOps]` it is an ordinary native unit.

#### Scenario: Automount without its mount
- **WHEN** `srv-data.automount` with an `[X-CoreOps]` section is provided and no managed `srv-data.mount` exists
- **THEN** loading fails with `managed automount artifact requires matching mount artifact: srv-data`

### Requirement: Service mount references
A selected service SHALL reference a managed mount when any of its base `.container` or `.pod` artifacts (drop-ins are not considered) has `RequiresMountsFor=` naming the mount's `Where=` or a path below it, or `After=`/`Requires=` naming the mount or automount unit. Mounts from any selected service can be referenced. Names that match no managed mount are not mount references.

#### Scenario: Reference by unit name
- **WHEN** `immich.container` has `Requires=var-lib-immich-media.mount` and that managed mount is selected
- **THEN** service `immich` depends on mount `var-lib-immich-media` with consumed path `/var/lib/immich/media`

#### Scenario: Unknown unit name is not a reference
- **WHEN** a container has `Requires=missing.mount` and no managed mount `missing` exists
- **THEN** no mount dependency is recorded and loading does not fail

### Requirement: Consumer dependency directives
For each service that references managed mounts, core-ops SHALL append to every `.container` and `.pod` artifact of that service a line `# mount-dependencies: core-ops`, then one `[Unit]` section and no other: `RequiresMountsFor=` lists the referenced mounts' `Where=` paths; `After=` and `Requires=` list each referenced mount unit and, with automount, its automount unit. Values are de-duplicated, sorted and space-separated.

#### Scenario: Automount-backed consumer
- **WHEN** service `immich` references managed mount `srv-immich-media` with automount enabled
- **THEN** `immich.container` gains, under `[Unit]`, `RequiresMountsFor=/srv/immich/media` and `After=` and `Requires=` both set to `srv-immich-media.automount srv-immich-media.mount`
- **AND** the appended block contains no `[Service]` section

#### Scenario: Path dependency is honoured by systemd
- **WHEN** a consumer of managed mount `var-lib-immich-media` has been applied and systemd has reloaded its units
- **THEN** the consumer's generated service reports `/var/lib/immich/media` in its `RequiresMountsFor` property and systemd logs no `Unknown key 'RequiresMountsFor'` warning for it

### Requirement: Mounts activate before consumers
When managed mounts and their consumers are created in the same apply, core-ops SHALL write and activate the mount or automount unit before starting the consuming service.

#### Scenario: Mount started before service
- **WHEN** `var-lib-immich-media.mount` and `immich.container` are both new
- **THEN** `systemctl start var-lib-immich-media.mount` runs before `systemctl start immich.service`

### Requirement: Automount activation
When a `.mount` has an `.automount` with the same stem in desired state, the plan steps for creating or changing them SHALL start or restart the automount unit and SHALL NOT start or restart the `.mount` unit. A runtime recovery start (see reconciliation) still starts the `.mount` unit directly when it failed verification before apply, which includes the apply that first adds it.

#### Scenario: Automount started first on first apply
- **WHEN** `srv-immich-media.mount`, `srv-immich-media.automount` and `immich.container` are new and `core-ops apply` runs
- **THEN** apply starts `srv-immich-media.automount`, then `immich.service`, then `srv-immich-media.mount`

#### Scenario: Changed automount-backed mount
- **WHEN** only the contents of an existing automount-backed `srv-immich-media.mount` change and its pre-apply verification succeeded
- **THEN** apply rewrites the mount unit and reloads systemd without starting or restarting `srv-immich-media.mount`

### Requirement: Mountpoint preparation
At the start of every apply that has at least one action, before writing any file, core-ops SHALL create `Where=` and missing parents for each desired managed mount with `CreateMountpoint` true whose mount or automount unit file does not yet exist in the systemd unit directory. An existing directory, or symlink to one, SHALL be accepted unchanged. No ownership or mode is applied.

#### Scenario: Missing mountpoint created
- **WHEN** a new managed mount targets a `Where=` that does not exist
- **THEN** apply creates the directory and its parents before writing and starting the mount unit

#### Scenario: Existing symlink accepted
- **WHEN** `Where=` is a symlink to an existing directory
- **THEN** apply succeeds without modifying it

#### Scenario: Unit already on host
- **WHEN** the managed mount unit file already exists in the systemd unit directory
- **THEN** apply skips mountpoint creation and rewrites the unit

### Requirement: Mountpoint preparation failures
An apply that has at least one action SHALL fail before writing any file, with an error containing `mountpoint exists and is not a directory: <path>` when a mountpoint it would prepare exists as something other than a directory or symlink to one, and with an error containing `mountpoint missing and CreateMountpoint=false: <path>` when a managed mount has `CreateMountpoint` false and its `Where=` does not exist, even if its unit file is already on the host.

#### Scenario: CreateMountpoint disabled
- **WHEN** a managed mount has `CreateMountpoint=false`, its `Where=` does not exist, and an apply with actions runs
- **THEN** apply fails with an error containing `mountpoint missing and CreateMountpoint=false: <Where>`

### Requirement: Mount verification
After apply, a managed mount without automount SHALL verify only when its unit is active and `Where=` is a mount point in `/proc/self/mountinfo` (or the file named by `CORE_OPS_MOUNTINFO_PATH`; if unreadable, existence of `Where=` is used). Failures SHALL read `blocked: unit not active: <State>` or `degraded: mount target not mounted`.

#### Scenario: Active and mounted
- **WHEN** the mount unit is active and mountinfo lists its `Where=`
- **THEN** verification of the mount succeeds

#### Scenario: Active but not mounted
- **WHEN** the mount unit is active but mountinfo does not list its `Where=`
- **THEN** verification fails with `degraded: mount target not mounted`

### Requirement: Automount verification
For a managed mount with automount enabled, an inactive or unknown `.mount` unit SHALL be accepted when the automount unit is active; otherwise verification SHALL fail with `blocked: automount unit not active: <State>` or `blocked: automount unit not found`. The automount unit itself SHALL verify only when active.

#### Scenario: Idle automount
- **WHEN** the `.mount` unit is inactive and the `.automount` unit is active
- **THEN** verification of both units succeeds

### Requirement: Mount-aware run summaries
When any planned change involves a mount or automount, the `plan` run summary carried by its journald audit event SHALL be `planned mount-backed changes`. `apply` and `agent` runs SHALL use the general convergence summary (no mount-specific summary); a mount failure SHALL be reported through that mount artifact's verification result, whose detail starts with `blocked:` or `degraded:`, and the run fails with failure class verify.

#### Scenario: Blocked mount
- **WHEN** an apply with managed mounts ends with a mount unit inactive
- **THEN** the run fails with failure class verify and the mount's verification result detail is `blocked: unit not active: Inactive`

#### Scenario: Recovery converges
- **WHEN** a later apply finds the mount unit active and its target mounted
- **THEN** the mount's verification succeeds and the run succeeds with summary `converged`

### Requirement: Running consumers are left running on mount failure
core-ops SHALL NOT plan a stop or restart of a consuming service because its managed mount verifies as degraded or blocked. The only action apply adds for such a mount is a start of the failed mount unit itself; core-ops does not otherwise gate later consumer starts.

#### Scenario: Mount lost under a running service
- **WHEN** a managed mount degrades while `immich.service` is active and desired state is unchanged
- **THEN** apply starts the mount unit, reports the mount as `degraded: mount target not mounted` if it stays unmounted, and plans no stop or restart of `immich.service`

### Requirement: Mount failure diagnostics
CLI error diagnostics SHALL attach a mount-specific help line: for `busy mount removal` errors, to stop dependent managed services and ensure the mount target is no longer active; for `degraded:` errors, to restore the backing mount; for `blocked:` or `mount target not mounted` errors, to fix the mount source or unit state.

#### Scenario: Busy removal help
- **WHEN** apply fails with `busy mount removal: /var/lib/immich/media`
- **THEN** the diagnostic help tells the operator to stop dependent managed services and ensure the mount target is no longer active before retrying

### Requirement: Managed mount removal
When an observed `.mount` or `.automount` is removed from desired state, the plan SHALL stop the unit, delete it and reload systemd, automount before mount. Before deleting either file, apply SHALL stop every `.container` and `.pod` service in desired state, then, if the `Where=` read from the on-host unit is still a mount point, fail with an error containing `busy mount removal: <Where>` and leave the file in place.

#### Scenario: Busy mount
- **WHEN** a managed mount is being removed and its `Where=` is still listed in mountinfo
- **THEN** apply stops the desired container services, fails with an error containing `busy mount removal: <Where>` and leaves the unit file in place

### Requirement: Stale managed mount discovery
When reading observed state, core-ops SHALL include a `.mount` or `.automount` file from the systemd unit directory if it is in desired state, if it is the `.mount` peer of a desired `.automount`, or if its contents contain `[X-CoreOps]` or `# Managed by CoreOps`. Other mount files are ignored and never removed.

#### Scenario: Managed leftover discovered
- **WHEN** `var-lib-immich-media.mount` containing `[X-CoreOps]` is on the host but no longer desired
- **THEN** it appears in observed state and the plan removes it

#### Scenario: Unmanaged mount ignored
- **WHEN** an operator-authored `.mount` without `[X-CoreOps]` or the marker is on the host and not desired
- **THEN** core-ops neither observes nor removes it

### Requirement: Mount reapply is idempotent
When the managed mount units and related config on the host already match desired state, planning SHALL produce no actions for them.

#### Scenario: Unchanged mount
- **WHEN** a managed mount and its related config file are unchanged since the last apply
- **THEN** the plan contains no actions
