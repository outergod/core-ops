## MODIFIED Requirements

### Requirement: Config restart deduplication
Each consuming workload SHALL get at most one config-driven restart per plan, even when several of its config files change. A config-driven restart SHALL be omitted when the plan already restarts that workload, or starts it again after stopping it for a socket start or restart (quadlet-artifacts Socket start and restart sequence), whether the existing action names the quadlet file or the runtime unit.

#### Scenario: Container and its config both change
- **WHEN** `app.container` changes and its `/etc/runner/env` also changes while `app.service` is active
- **THEN** the plan contains exactly one restart for `app`

#### Scenario: Socket-activated container and its config both change
- **WHEN** `app.socket` and `app.container` are desired, `app.container` changes and its config file also changes
- **THEN** the plan contains exactly one restart for `app`

#### Scenario: Socket and consumed config change while the service runs
- **WHEN** `app.socket` changes, `app.container` is unchanged and references the changed `/etc/runner/env`, and `app.service` is active
- **THEN** the plan stops `app.service`, restarts `app.socket` and starts `app.service`, and contains no config-driven restart of `app.service`
