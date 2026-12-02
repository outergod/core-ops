## MODIFIED Requirements

### Requirement: Unit lifecycle on change
For an artifact whose desired contents differ from the host file, core-ops SHALL rewrite the file, run a daemon-reload and restart the runtime unit, with the same exceptions as on create. A changed `.network` follows Network change lifecycle instead. The running instances of a changed template are handled as defined by `unit-activation`; a running on-demand unit keeps its old definition until its next activation.

#### Scenario: Changed container
- **WHEN** the desired contents of `alpha.container` differ from the file on the host
- **THEN** the plan rewrites it, reloads systemd and restarts `alpha.service`

#### Scenario: Changed template
- **WHEN** the desired contents of `site-build@.container` differ from the file on the host
- **THEN** the plan rewrites it and reloads systemd, and does not restart `site-build@.service`

## ADDED Requirements

### Requirement: Network change lifecycle
A changed `.network` whose `[Network]` section is unchanged, ignoring comment and blank lines and whitespace around `=` but not line order, SHALL only be rewritten and reloaded, with no stop, start or restart of `<stem>-network.service` or its consumers. When the section differs, the network SHALL be recreated as defined by Network recreation.

#### Scenario: Network change outside its settings
- **WHEN** only the `[Unit]` section or comments of `lan.network` differ from the host file
- **THEN** the plan rewrites it and reloads systemd, and has no stop, start or restart for `lan-network.service` or its consumers

#### Scenario: Reordered repeated keys
- **WHEN** the two `Subnet=` lines of `lan.network` swap places
- **THEN** the network is recreated

### Requirement: Network recreation
To recreate a network, apply SHALL write the file and reload systemd, stop every active consumer, stop `<stem>-network.service`, remove the old podman network with `podman network rm`, then start `<stem>-network.service` and every stopped consumer that is neither socket-activated nor on-demand. A consumer is a desired `.container` or `.pod` that names the network in `Network=`. Inactive consumers SHALL NOT be started.

#### Scenario: Subnet change with a running consumer
- **WHEN** the `Subnet=` of `lan.network` changes and the consumer `app.service` is active
- **THEN** apply stops `app.service`, stops `lan-network.service`, removes the old network, starts `lan-network.service` and starts `app.service`, in that order

#### Scenario: Inactive consumer
- **WHEN** the settings of `lan.network` change and its consumer `batch.service` is inactive
- **THEN** the plan neither stops nor starts `batch.service`

### Requirement: Recreated network name
The name of the network to remove SHALL come from the host file: its `NetworkName=`, else `systemd-<stem>`. When no podman network of that name exists, the removal SHALL be skipped.

#### Scenario: Renamed network
- **WHEN** the host file of `lan.network` has no `NetworkName=` and the desired file sets `NetworkName=lan`
- **THEN** apply removes the podman network `systemd-lan`, and the started `lan-network.service` creates `lan`

#### Scenario: Network never created
- **WHEN** the settings of `lan.network` change and no podman network `systemd-lan` exists
- **THEN** apply runs no `podman network rm` and starts `lan-network.service`

### Requirement: Network recreation pre-flight
Before any mutation, apply SHALL list the containers attached to each network it will recreate. If one is neither a consumer the plan stops nor a template instance handled by Network recreation with template instances, apply SHALL fail with `blocked: network <name> is in use by <container>` and change nothing.

#### Scenario: Container started by hand
- **WHEN** the settings of `lan.network` change and a container that no desired unit manages is attached to it
- **THEN** apply fails with `blocked: network systemd-lan is in use by <container>` before writing any file

### Requirement: Network recreation with template instances
When running instances of a consumer template are attached to a network being recreated, they SHALL be stopped and started like consumers if `--restart-instances` is given. Otherwise the network SHALL be classified `blocked` with the cause `network is in use by running instances of <template>; rerun with --restart-instances`, and it is not recreated.

#### Scenario: Template instance without the opt-in
- **WHEN** the settings of `lan.network` change, `site-build@main.service` of the consumer template `site-build@.container` is running, and `--restart-instances` is not given
- **THEN** `lan.network` is classified `blocked` with the cause naming `site-build@.container`, and nothing is recreated

#### Scenario: Template instance with the opt-in
- **WHEN** the same holds but `--restart-instances` is given
- **THEN** apply stops `site-build@main.service` before removing the network and starts it after `lan-network.service`

### Requirement: Volume settings note
core-ops SHALL never remove a podman volume. The plan entry of a changed `.volume` SHALL carry the note `volume settings take effect only when the volume is recreated; core-ops never deletes volumes`.

#### Scenario: Volume changed
- **WHEN** the desired contents of an existing `gamma.volume` differ from the host file
- **THEN** its plan entry carries the volume note, and no plan step removes the volume
