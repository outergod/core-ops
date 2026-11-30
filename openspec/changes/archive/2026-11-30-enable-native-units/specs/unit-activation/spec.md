## ADDED Requirements

### Requirement: Installable native units
A desired native unit (`.socket`, `.timer`, `.path`, `.target`, `.mount` or `.automount`) that is not a template SHALL be installable when its `[Install]` section assigns a non-empty `WantedBy=`, `RequiredBy=`, `UpheldBy=` or `Alias=`. Assignments allow whitespace around `=`, and comment lines are skipped. Quadlets, socket drop-ins, config payloads and templates SHALL never be installable.

#### Scenario: Timer wanted by timers.target
- **WHEN** `site-fetch.timer` contains `[Install]` with `WantedBy=timers.target`
- **THEN** `site-fetch.timer` is installable

#### Scenario: Unit without an Install section
- **WHEN** `inbox.path` has no `[Install]` section
- **THEN** `inbox.path` is not installable

#### Scenario: Install section with only Also=
- **WHEN** `web.socket` contains `[Install]` with only `Also=web-tls.socket`
- **THEN** `web.socket` is not installable

#### Scenario: Container with an Install section
- **WHEN** `alpha.container` contains `[Install]` with `WantedBy=default.target`
- **THEN** `alpha.container` is not installable; Podman's generator applies its `[Install]`

#### Scenario: Template timer
- **WHEN** `backup@.timer` contains `[Install]` with `WantedBy=timers.target`
- **THEN** `backup@.timer` is not installable, and core-ops never enables or disables it

### Requirement: Native unit enable and disable lifecycle
After writing a created or changed installable unit, the plan SHALL run `systemctl reenable <unit>`. After writing a changed native unit that is no longer installable, it SHALL run `systemctl disable <unit>`. Before deleting a removed native unit's file, and after stopping it, it SHALL run `systemctl disable <unit>`. Enabling SHALL NOT start a unit. With `apply --no-reload`, both commands SHALL get `--no-reload`. `Alias=` links SHALL NOT count as managed units.

#### Scenario: New timer
- **WHEN** `site-fetch.timer` with `WantedBy=timers.target` is added and `core-ops apply` runs
- **THEN** apply writes it, reloads systemd, runs `systemctl reenable site-fetch.timer` and then `systemctl start site-fetch.timer`

#### Scenario: Changed install target
- **WHEN** `web.socket` changes from `WantedBy=sockets.target` to `WantedBy=multi-user.target`
- **THEN** apply rewrites it and runs `systemctl reenable web.socket`, leaving only the `multi-user.target` link

#### Scenario: Install section removed
- **WHEN** `web.socket` changes and no longer has an installable `[Install]` section
- **THEN** apply rewrites it and runs `systemctl disable web.socket`

#### Scenario: Removed timer
- **WHEN** `site-fetch.timer` is no longer desired
- **THEN** apply runs `systemctl stop site-fetch.timer`, then `systemctl disable site-fetch.timer`, then deletes the file and reloads systemd

#### Scenario: New container
- **WHEN** `alpha.container` is added
- **THEN** the plan contains no enable or disable step

#### Scenario: Alias link
- **WHEN** an enabled `site-fetch.timer` sets `Alias=fetch-alias.timer` and `core-ops plan` runs with no source changes
- **THEN** the plan has no entry for `fetch-alias.timer`

### Requirement: Enablement verification
Verification SHALL fail an installable unit whose observed `UnitFileState` is `masked` with `unit masked`, before its activity checks. It SHALL fail one whose `UnitFileState` is anything else but `enabled` with `unit not enabled: <state>`, after its activity checks, so an inactive unit that is not masked keeps its activity failure detail. Units that are not installable SHALL NOT be checked for enablement.

#### Scenario: Timer disabled out of band
- **WHEN** `site-fetch.timer` is installable, active and `disabled`
- **THEN** verification fails for `site-fetch.timer` with `unit not enabled: disabled`

#### Scenario: Masked socket
- **WHEN** `web.socket` is installable and `masked`
- **THEN** verification fails for `web.socket` with `unit masked`

#### Scenario: Unit without an Install section
- **WHEN** `inbox.path` is not installable, active and `static`
- **THEN** verification passes for `inbox.path`

### Requirement: Enablement recovery
For an installable unit that is neither `enabled` nor `masked` and has no enable or disable step in the plan, `apply` and `agent` SHALL add `systemctl reenable <unit>` as runtime recovery, besides any recovery start. The plan SHALL classify such a unit `recover`. A masked unit SHALL get no recovery step at all, neither enable nor start.

#### Scenario: Re-enable after a manual disable
- **WHEN** `site-fetch.timer` is installable, active and `disabled`, and `core-ops apply` runs with no source changes
- **THEN** apply runs `systemctl reenable site-fetch.timer`, runs no start, and reports converged

#### Scenario: Disabled and stopped
- **WHEN** `site-fetch.timer` is installable, `inactive` and `disabled`
- **THEN** apply runs `systemctl reenable site-fetch.timer` and `systemctl start site-fetch.timer`

#### Scenario: Plan shows the recovery
- **WHEN** `site-fetch.timer` is installable, active and `disabled`, and `core-ops plan` runs
- **THEN** its entry is `recover` with a cause naming `unit not enabled: disabled`

#### Scenario: Masked unit is left alone
- **WHEN** `web.socket` is installable, `masked` and `inactive`, and `core-ops apply` runs
- **THEN** apply runs no enable, disable or start for `web.socket`, and reports `unit masked`
