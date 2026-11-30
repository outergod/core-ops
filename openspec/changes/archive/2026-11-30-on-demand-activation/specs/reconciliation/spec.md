## MODIFIED Requirements

### Requirement: Config change restarts active consumers
When a managed config file is added, changed or removed, the executable plan SHALL restart every desired workload that references the file and whose runtime unit is currently active, except on-demand units. A workload references a file through `EnvironmentFile=` naming its path, or through `Volume=` whose source is that path or one of its parent directories. Restarts target the runtime unit name and run after the config file is written.

#### Scenario: Changed env file restarts running container
- **WHEN** `/etc/runner/env` changes and the active `app.container` declares `EnvironmentFile=/etc/runner/env`
- **THEN** the plan contains a restart of `app.service` after the write of `/etc/runner/env`

#### Scenario: Removed config file mounted as a volume
- **WHEN** `/etc/app/config` is removed from desired state and the active `app.container` declares `Volume=/etc/app/config:/cfg:Z`
- **THEN** the plan contains a restart of `app.service`

#### Scenario: New config file for a running container
- **WHEN** `/etc/runner/env` is added and the consuming `app.service` is already active
- **THEN** the plan contains a restart of `app.service`

### Requirement: Post-apply verification
After execution, apply SHALL re-read observed state and verify every desired workload except config files, socket drop-ins and templates through its runtime unit. An active unit SHALL pass. A missing or inactive unit SHALL fail with a detail such as `unit not found` or `unit not active: <state>`. Kind-specific acceptance rules, and unit-activation/On-demand unit health for on-demand units, SHALL be applied on top of this check.

#### Scenario: Unit stays inactive
- **WHEN** `alpha.service` is still inactive after execution
- **THEN** verification records a failure for it with detail `unit not active: Inactive`

#### Scenario: Template without running instances
- **WHEN** `site-build@.container` is desired and none of its instances runs after execution
- **THEN** verification records no failure for it and the template does not prevent convergence

## ADDED Requirements

### Requirement: On-demand units get no restart classification
Neither dependency-driven restart rule SHALL reclassify an on-demand unit (unit-activation/On-demand unit recognition): a no_op on-demand object stays no_op when a dependency is classified create, update, replace or restart, and when its contents reference a deleted config path. This matches the executable plan, which never restarts it (unit-activation/On-demand activation guard).

#### Scenario: On-demand unit depending on a changed config
- **WHEN** a config object is classified update and the unchanged on-demand `site-fetch.container` depends on it
- **THEN** `site-fetch.container` stays classified no_op

#### Scenario: On-demand unit referencing a deleted config
- **WHEN** `/etc/site-fetch/env` is deleted and the unchanged on-demand `site-fetch.container` still declares `EnvironmentFile=/etc/site-fetch/env`
- **THEN** `site-fetch.container` stays classified no_op

### Requirement: Failed on-demand unit drift record
A failed on-demand unit (unit-activation/On-demand unit health) without another drift record SHALL add a runtime_variance drift record with basis `runtime_verification`, attention required, and no automatic action.

#### Scenario: Failed on-demand unit
- **WHEN** the on-demand `site-deploy.service` failed its last run and `site-deploy.container` has no other drift record
- **THEN** a runtime_variance record with basis `runtime_verification` is produced for it, with attention required and without automatic action
