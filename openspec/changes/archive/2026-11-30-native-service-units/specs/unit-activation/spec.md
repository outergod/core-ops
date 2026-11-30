## MODIFIED Requirements

### Requirement: On-demand unit recognition
The runtime unit of a desired `.container` or native `.service` that is not a template SHALL be on-demand when its `[X-CoreOps]` section sets `Activation=on-demand`, or when a desired `.timer` or `.path` that is not a template names it as its target: the last `Unit=` assignment in the unit's `[Timer]` or `[Path]` section, else `<stem>.service`. Assignments allow whitespace around `=`, and comment lines are skipped. A target that is not the runtime unit of such a desired unit SHALL be ignored.

#### Scenario: Timer names its service
- **WHEN** `site-fetch.timer` contains `Unit=site-fetch.service` and `site-fetch.container` is desired
- **THEN** `site-fetch.service` is on-demand

#### Scenario: Timer without Unit=
- **WHEN** `backup.timer` has no `Unit=` and `backup.container` is desired
- **THEN** `backup.service` is on-demand

#### Scenario: Path unit
- **WHEN** `inbox.path` contains `Unit = import.service` and `import.container` is desired
- **THEN** `import.service` is on-demand

#### Scenario: Explicit marker
- **WHEN** `site-deploy.container` contains `[X-CoreOps]` with `Activation=on-demand` and no timer or path names it
- **THEN** `site-deploy.service` is on-demand

#### Scenario: Template timer
- **WHEN** `backup@.timer` is desired and `backup.container` is desired
- **THEN** `backup.service` is not on-demand because of `backup@.timer`

#### Scenario: Timer target outside desired state
- **WHEN** `site-fetch.timer` names `site-build@main.service`
- **THEN** no managed unit becomes on-demand and the plan does not fail

#### Scenario: Timer names a native service
- **WHEN** `cleanup.timer` contains `Unit=cleanup.service` and a native `cleanup.service` is desired
- **THEN** `cleanup.service` is on-demand

#### Scenario: Native service with the marker
- **WHEN** a native `rotate.service` contains `[X-CoreOps]` with `Activation=on-demand`
- **THEN** `rotate.service` is on-demand

### Requirement: Activation marker validation
`Activation=` in an `[X-CoreOps]` section SHALL accept only the value `on-demand`, and SHALL appear only in `.container` quadlets and native `.service` units. Any other value SHALL fail the load with `unsupported X-CoreOps Activation value in <unit>: <value>`; the key in any other unit SHALL fail the load with `X-CoreOps Activation is supported only in .container and .service units: <unit>`. Other `[X-CoreOps]` keys SHALL keep their current handling.

#### Scenario: Unknown value
- **WHEN** `site-deploy.container` contains `[X-CoreOps]` with `Activation=lazy`
- **THEN** the load fails with `unsupported X-CoreOps Activation value in site-deploy.container: lazy`

#### Scenario: Marker on a volume
- **WHEN** `cache.volume` contains `[X-CoreOps]` with `Activation=on-demand`
- **THEN** the load fails with `X-CoreOps Activation is supported only in .container and .service units: cache.volume`

### Requirement: Installable native units
A desired native unit (`.service`, `.socket`, `.timer`, `.path`, `.target`, `.mount` or `.automount`) that is not a template SHALL be installable when its `[Install]` section assigns a non-empty `WantedBy=`, `RequiredBy=`, `UpheldBy=` or `Alias=`. Assignments allow whitespace around `=`, and comment lines are skipped. Quadlets, socket drop-ins, config payloads and templates SHALL never be installable.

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

#### Scenario: Native service wanted by multi-user.target
- **WHEN** a native `relay.service` contains `[Install]` with `WantedBy=multi-user.target`
- **THEN** `relay.service` is installable
