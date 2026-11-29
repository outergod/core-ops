# Spec Delta

## ADDED Requirements

### Requirement: Template stems by unit kind
The loader SHALL accept a unit file whose stem ends in `@` only with the extension `.container`, `.volume`, `.network`, `.socket`, `.timer`, `.path` or `.target`. Such a file with the extension `.pod`, `.mount` or `.automount`, in a service or a host overlay, SHALL fail the load with `template unit not supported: <path>`. Drop-ins for an accepted template SHALL follow the same rules as for any unit of its kind.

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

### Requirement: Quadlet instance files are limited to containers
A `.volume`, `.network` or `.pod` file whose stem contains `@` anywhere other than as its last character, in a service or a host overlay, SHALL fail the load with `template instance file not supported: <path>`. A `.container` file with text after the `@`, such as `site-build@main.container`, SHALL load as an ordinary container.

#### Scenario: Volume instance file rejected
- **WHEN** `services/build/quadlet/cache@main.volume` exists
- **THEN** the load fails with `template instance file not supported: <path>/quadlet/cache@main.volume`

#### Scenario: Container instance file accepted
- **WHEN** `services/build/quadlet/site-build@main.container` exists
- **THEN** the desired state contains `site-build@main.container`

### Requirement: Runtime unit names are unique across selected services
Two desired artifacts whose runtime units, or template units, have the same name SHALL fail `plan` and `apply` after loading with `validation error: runtime unit conflict: <unit> (<a>, <b>)` and exit status 1, before any host state is changed. Runtime and template unit names follow quadlet-artifacts/Runtime unit names.

#### Scenario: Template volume and container share a unit name
- **WHEN** the selected services contain `cache@.volume` and `cache-volume@.container`
- **THEN** `core-ops plan` fails with `validation error: runtime unit conflict: cache-volume@.service (cache-volume@.container, cache@.volume)` and exits 1

#### Scenario: Volume and container share a unit name
- **WHEN** the selected services contain `data.volume` and `data-volume.container`
- **THEN** `core-ops plan` fails with `validation error: runtime unit conflict: data-volume.service (data-volume.container, data.volume)` and exits 1
