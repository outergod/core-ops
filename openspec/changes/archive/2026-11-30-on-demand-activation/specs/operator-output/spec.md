## MODIFIED Requirements

### Requirement: Plan action vocabulary
Plan entry `action` SHALL be one of `create`, `update`, `replace`, `delete`, `recover`, `restart`, `no_op`, `blocked` or `skipped`. The planner SHALL emit only `create`, `update`, `delete`, `recover`, `restart`, `no_op` and `blocked`; `replace` and `skipped` are reserved contract values that current plans never contain. A failed on-demand unit SHALL stay `no_op` (unit-activation/On-demand unit health).

#### Scenario: Runtime-only recovery
- **WHEN** an object's declarative state is unchanged but its runtime verification fails
- **THEN** its plan entry has action `recover`, not `no_op`

#### Scenario: Failed on-demand unit
- **WHEN** the on-demand `site-deploy.container` is unchanged and its last run failed
- **THEN** its plan entry has action `no_op` and one cause of kind `runtime_variance`

## ADDED Requirements

### Requirement: Plan line for a failed on-demand unit
Beneath the `no_op` entry of a failed on-demand unit, human plan output SHALL print the indented line `last run failed: <result>; on-demand units are not started by core-ops`.

#### Scenario: Failed deploy job
- **WHEN** the on-demand `site-deploy.service` failed with `Result=exit-code` and `core-ops plan` runs
- **THEN** beneath `container/site-deploy.container` in the Unchanged group the plan prints `last run failed: exit-code; on-demand units are not started by core-ops`
