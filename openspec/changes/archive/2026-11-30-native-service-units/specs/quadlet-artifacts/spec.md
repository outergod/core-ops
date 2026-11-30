## MODIFIED Requirements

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
