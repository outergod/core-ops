## MODIFIED Requirements

### Requirement: Consumer dependency directives
For each service that references managed mounts, core-ops SHALL append to every `.container` and `.pod` artifact of that service a line `# mount-dependencies: core-ops`, then one `[Unit]` section and no other: `RequiresMountsFor=` lists the referenced mounts' `Where=` paths; `After=` and `Requires=` list each referenced mount unit and, with automount, its automount unit. Values are de-duplicated, sorted and space-separated.

#### Scenario: Automount-backed consumer
- **WHEN** service `immich` references managed mount `srv-immich-media` with automount enabled
- **THEN** `immich.container` gains, under `[Unit]`, `RequiresMountsFor=/srv/immich/media` and `After=` and `Requires=` both set to `srv-immich-media.automount srv-immich-media.mount`
- **AND** the appended block contains no `[Service]` section

#### Scenario: Path dependency is honoured by systemd
- **WHEN** a consumer of managed mount `var-lib-immich-media` has been applied and systemd has reloaded its units
- **THEN** the consumer's generated service reports `/var/lib/immich/media` in its `RequiresMountsFor` property and systemd logs no `Unknown key 'RequiresMountsFor'` warning for it
