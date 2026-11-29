# Spec Delta

## ADDED Requirements

### Requirement: Agent template instance restart opt-in
`core-ops agent` SHALL restart running instances of changed templates only when `--restart-instances` is given or, without the flag, `CORE_OPS_RESTART_INSTANCES` is `1` or `true`. An unset or empty variable, `0` or `false` SHALL leave restarts off. Any other value SHALL fail the run with exit 1 and `invalid CORE_OPS_RESTART_INSTANCES value: <value>` before the status snapshot is read.

#### Scenario: Default agent run
- **WHEN** `site-build@.container` changes, `site-build@main.service` runs, and `core-ops agent` runs with neither the flag nor the variable
- **THEN** the agent rewrites the template, leaves `site-build@main.service` running, and logs that it keeps the old definition until its next start

#### Scenario: Opt-in from a drop-in
- **WHEN** a drop-in on `core-ops.service` sets `Environment=CORE_OPS_RESTART_INSTANCES=1` and the same template change is reconciled
- **THEN** the agent restarts `site-build@main.service` after rewriting the template and reloading systemd

#### Scenario: Invalid value
- **WHEN** `CORE_OPS_RESTART_INSTANCES=sometimes` is set and `core-ops agent` runs
- **THEN** the process exits 1 with `invalid CORE_OPS_RESTART_INSTANCES value: sometimes` and nothing is reconciled
