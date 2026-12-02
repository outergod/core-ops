## MODIFIED Requirements

### Requirement: Structured core-ops actions
A `coreops_action` step SHALL render its `action` (`init`, `plan`, `apply`, `explain`, `status` or `agent`) into a `sudo <core-ops> <action>` command. `init` SHALL pass the repository (`fixture` meaning the materialized fixture), the revision and `--force` when set. `plan`, `apply`, `explain` and `agent` SHALL pass `--host` when set and `--quadlet-dir /etc/containers/systemd/core-ops --systemd-unit-dir /etc/systemd/system`. `status` SHALL take no arguments.

#### Scenario: Init from fixture
- **WHEN** an `init` action declares `repository_source: fixture` and `revision: demo-uat-v2`
- **THEN** the guest runs `sudo <core-ops> init <fixture repo URL> demo-uat-v2`

### Requirement: Scenario validation
Loading a scenario SHALL fail with a validation error when `scenario_id`, `behavioral_claim`, `rationale` or `fixtures.revision_under_test` is blank, when `steps`, `assertions` or `scenario_classes` is empty, when `repository_evolution` is declared with no `revisions`, or when a step's `expected_exit_behavior` is neither `success` nor `failure`.

#### Scenario: Scenario without assertions
- **WHEN** a scenario declares steps but an empty `assertions` list
- **THEN** loading fails with `scenario must contain at least one assertion`

#### Scenario: Scenario without rationale
- **WHEN** a scenario has an empty `rationale`
- **THEN** loading fails with `rationale must be present`

#### Scenario: Unknown expected exit behavior
- **WHEN** a step declares `expected_exit_behavior: maybe`
- **THEN** loading fails with `step `<step_id>` has unsupported expected_exit_behavior `maybe``

## ADDED Requirements

### Requirement: Adoption in actions
A `plan` or `apply` action that sets `adopt: true` SHALL also pass `--adopt`.

#### Scenario: Apply with adoption
- **WHEN** an `apply` action declares `host: test-vm` and `adopt: true`
- **THEN** the guest runs `sudo <core-ops> apply --host test-vm --quadlet-dir /etc/containers/systemd/core-ops --systemd-unit-dir /etc/systemd/system --adopt`

### Requirement: Expected step failure
A `guest_command`, `mutate_state` or `coreops_action` step that declares `expected_exit_behavior: failure` SHALL pass when its command exits non-zero and fail when it exits `0`. `expected_exit_behavior: success` is the default.

#### Scenario: Expected failure
- **WHEN** a `coreops_action` step declares `expected_exit_behavior: failure` and its command exits `1`
- **THEN** the step status is `passed` with exit code `1` recorded
