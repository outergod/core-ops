## MODIFIED Requirements

### Requirement: Supported mutation actions
A plan SHALL consist only of these host mutations: create a mountpoint directory, write a managed file, delete a managed file, `systemctl daemon-reload`, `systemctl start`, `restart` or `stop`, and `systemctl reenable` or `disable` of a native unit (unit-activation/Native unit enable and disable lifecycle). A computed plan containing any other step SHALL fail planning with a validation error `unsupported mutation action: <step>` before anything is applied.

#### Scenario: Unknown action rejected
- **WHEN** a computed plan contains a step outside the supported set
- **THEN** planning fails with a validation error naming the unsupported step and nothing is applied

#### Scenario: Enable step accepted
- **WHEN** a computed plan contains `systemctl reenable site-fetch.timer`
- **THEN** planning succeeds
