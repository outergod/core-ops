## ADDED Requirements

### Requirement: Plan exit status
After printing a successful plan, `core-ops plan` SHALL exit with status 0. With `--detailed-exitcode`, it SHALL instead exit 3 when the plan has an entry whose action is not `no_op` or `skipped`, and 0 otherwise. Errors SHALL keep status 1 and command-line usage errors status 2, with or without the flag. The flag SHALL NOT change the printed output.

#### Scenario: Converged host
- **WHEN** every plan entry is `no_op` and `core-ops plan --detailed-exitcode` runs
- **THEN** the plan is printed and the process exits with status 0

#### Scenario: Pending change
- **WHEN** one plan entry is `update` and `core-ops plan --detailed-exitcode --json` runs
- **THEN** the plan JSON is printed and the process exits with status 3

#### Scenario: Blocked entry
- **WHEN** the only entry that is not `no_op` is `blocked` and `core-ops plan --detailed-exitcode` runs
- **THEN** the process exits with status 3

#### Scenario: Default status with changes
- **WHEN** one plan entry is `update` and `core-ops plan` runs without the flag
- **THEN** the process exits with status 0

#### Scenario: Plan error with the flag
- **WHEN** the source repository fails to load and `core-ops plan --detailed-exitcode` runs
- **THEN** the process exits with status 1
