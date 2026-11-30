## MODIFIED Requirements

### Requirement: Systemd payload kind
Files directly under a service's `systemd/` directory SHALL be native systemd units with the extension `.service`, `.socket`, `.mount`, `.automount`, `.timer`, `.target` or `.path`. A file with any other extension, or with none, SHALL fail with `systemd payload kind cannot accept file: <path>`. Files whose name begins with `.` SHALL be ignored.

#### Scenario: Timer, target and path units load
- **WHEN** a service's `systemd/` contains `a.timer`, `a.target` and `a.path`
- **THEN** all three appear in the desired state

#### Scenario: Container placed under systemd
- **WHEN** `services/alpha/systemd/foo.container` exists
- **THEN** the load fails with `systemd payload kind cannot accept file: <path>`

#### Scenario: Native service loads
- **WHEN** a service's `systemd/` contains `cleanup.service`
- **THEN** `cleanup.service` appears in the desired state as a native service

### Requirement: Template stems by unit kind
The loader SHALL accept a unit file whose stem ends in `@` only with the extension `.container`, `.volume`, `.network`, `.service`, `.socket`, `.timer`, `.path` or `.target`. Such a file with the extension `.pod`, `.mount` or `.automount`, in a service or a host overlay, SHALL fail the load with `template unit not supported: <path>`. Drop-ins for an accepted template SHALL follow the same rules as for any unit of its kind.

#### Scenario: Template container with a drop-in
- **WHEN** `services/build/quadlet/site-build@.container` and `services/build/quadlet/site-build@.container.d/10-env.conf` exist
- **THEN** the desired state contains `site-build@.container` with the drop-in merged into it

#### Scenario: Template timer
- **WHEN** `services/backup/systemd/backup@.timer` exists
- **THEN** the desired state contains `backup@.timer`

#### Scenario: Template volume
- **WHEN** `services/build/quadlet/cache@.volume` exists
- **THEN** the desired state contains `cache@.volume`

#### Scenario: Template pod rejected
- **WHEN** `services/build/quadlet/grp@.pod` exists
- **THEN** the load fails with `template unit not supported: <path>/quadlet/grp@.pod`

#### Scenario: Template native service
- **WHEN** `services/backup/systemd/backup@.service` exists
- **THEN** the desired state contains `backup@.service`

### Requirement: Runtime unit names are unique across selected services
Two desired artifacts whose runtime units, or template units, have the same name SHALL fail `plan` and `apply` after loading with `validation error: runtime unit conflict: <unit> (<a>, <b>)` and exit status 1, before any host state is changed. Runtime and template unit names follow quadlet-artifacts/Runtime unit names.

#### Scenario: Template volume and container share a unit name
- **WHEN** the selected services contain `cache@.volume` and `cache-volume@.container`
- **THEN** `core-ops plan` fails with `validation error: runtime unit conflict: cache-volume@.service (cache-volume@.container, cache@.volume)` and exits 1

#### Scenario: Volume and container share a unit name
- **WHEN** the selected services contain `data.volume` and `data-volume.container`
- **THEN** `core-ops plan` fails with `validation error: runtime unit conflict: data-volume.service (data-volume.container, data.volume)` and exits 1

#### Scenario: Native service and container share a unit name
- **WHEN** the selected services contain `systemd/app.service` and `quadlet/app.container`
- **THEN** `core-ops plan` fails with `validation error: runtime unit conflict: app.service (app.container, app.service)` and exits 1
