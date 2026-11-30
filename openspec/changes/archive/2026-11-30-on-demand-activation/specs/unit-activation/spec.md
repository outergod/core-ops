## ADDED Requirements

### Requirement: On-demand unit recognition
The runtime unit of a desired `.container` SHALL be on-demand when the quadlet's `[X-CoreOps]` section sets `Activation=on-demand`, or when a desired `.timer` or `.path` that is not a template names it as its target: the last `Unit=` assignment in the unit's `[Timer]` or `[Path]` section, else `<stem>.service`. Assignments allow whitespace around `=`, and comment lines are skipped. A target that is not the runtime unit of a desired `.container` SHALL be ignored.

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

### Requirement: Activation marker validation
`Activation=` in an `[X-CoreOps]` section SHALL accept only the value `on-demand`, and SHALL appear only in `.container` quadlets. Any other value SHALL fail the load with `unsupported X-CoreOps Activation value in <unit>: <value>`; the key in any other unit SHALL fail the load with `X-CoreOps Activation is supported only in .container quadlets: <unit>`. Other `[X-CoreOps]` keys in quadlets SHALL keep their current handling.

#### Scenario: Unknown value
- **WHEN** `site-deploy.container` contains `[X-CoreOps]` with `Activation=lazy`
- **THEN** the load fails with `unsupported X-CoreOps Activation value in site-deploy.container: lazy`

#### Scenario: Marker on a volume
- **WHEN** `cache.volume` contains `[X-CoreOps]` with `Activation=on-demand`
- **THEN** the load fails with `X-CoreOps Activation is supported only in .container quadlets: cache.volume`

### Requirement: On-demand activation guard
core-ops SHALL NOT start or restart an on-demand unit, whichever rule would otherwise schedule it, including the lifecycle on create and change, config-driven restarts, the service start for a created socket, and runtime recovery. The one exception is the socket service pass, which starts again a service that the same plan stopped for a socket start or restart. An on-demand unit SHALL still be stopped when its quadlet is removed and when a socket start or restart requires it.

#### Scenario: New timer-driven container
- **WHEN** `site-fetch.container` and `site-fetch.timer` (`Unit=site-fetch.service`) are added and `core-ops apply` runs
- **THEN** apply writes both files, reloads systemd, starts `site-fetch.timer`, and runs no `systemctl start site-fetch.service`

#### Scenario: Changed on-demand container
- **WHEN** the desired contents of the on-demand `site-deploy.container` differ from the file on the host
- **THEN** the plan rewrites it and reloads systemd, and contains no start or restart of `site-deploy.service`

#### Scenario: Config change while an on-demand unit runs
- **WHEN** `/etc/site-fetch/env` changes, the on-demand `site-fetch.container` declares `EnvironmentFile=/etc/site-fetch/env`, and `site-fetch.service` is active
- **THEN** the plan contains no restart of `site-fetch.service`; the next activation reads the new file

#### Scenario: Socket change while an on-demand service runs
- **WHEN** `app.socket` changes, the active `app.service` is on-demand, and `core-ops apply` runs
- **THEN** apply stops `app.service`, restarts `app.socket` and starts `app.service` again

#### Scenario: Removed on-demand container
- **WHEN** `site-deploy.container` is no longer desired
- **THEN** the plan stops `site-deploy.service`, then removes the file and reloads systemd

### Requirement: On-demand unit health
Verification SHALL pass an on-demand unit when systemd loaded it and its last run succeeded (`Result=success`), whatever its active state. It SHALL fail with `unit not found` when the unit is not loaded, and with `last run failed: <result>` otherwise. A failed on-demand unit SHALL NOT be classified `recover`: the plan classifies it `no_op` with reason `on-demand unit's last run failed: <result>`, and apply reports the run as not converged.

#### Scenario: Successful run left the unit inactive
- **WHEN** the on-demand `site-fetch.service` is `inactive` with `Result=success` and `core-ops apply` runs with no source changes
- **THEN** apply starts nothing and reports converged

#### Scenario: Never run
- **WHEN** `site-fetch.service` was just created, is loaded and has never run
- **THEN** verification passes for `site-fetch.container`

#### Scenario: Run in progress
- **WHEN** the on-demand `site-fetch.service` is `activating` with `Result=success`
- **THEN** verification passes for `site-fetch.container`

#### Scenario: Last run failed
- **WHEN** the on-demand `site-deploy.service` is `failed` with `Result=exit-code` and `core-ops apply` runs
- **THEN** apply runs no `systemctl start site-deploy.service`, verification fails for `site-deploy.container` with `last run failed: exit-code`, and the outcome is not converged

#### Scenario: Plan shows the failed run
- **WHEN** the same host is planned
- **THEN** the entry for `site-deploy.container` is `no_op` with reason `on-demand unit's last run failed: exit-code`, and the plan contains no start
