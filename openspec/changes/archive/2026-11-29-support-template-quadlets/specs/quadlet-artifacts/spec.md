# Spec Delta

## MODIFIED Requirements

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
