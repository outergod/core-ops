## MODIFIED Requirements

### Requirement: Supported mutation actions
A plan SHALL consist only of these host mutations: create a mountpoint directory, write or delete a managed file, `systemctl daemon-reload`, `start`, `restart` or `stop`, `systemctl reenable` or `disable` of a native unit (unit-activation/Native unit enable and disable lifecycle), and `podman network rm` (quadlet-artifacts/Network recreation). A computed plan containing any other step SHALL fail planning with a validation error `unsupported mutation action: <step>` before anything is applied.

#### Scenario: Unknown action rejected
- **WHEN** a computed plan contains a step outside the supported set
- **THEN** planning fails with a validation error naming the unsupported step and nothing is applied

#### Scenario: Enable step accepted
- **WHEN** a computed plan contains `systemctl reenable site-fetch.timer`
- **THEN** planning succeeds

#### Scenario: Network removal step accepted
- **WHEN** a computed plan recreates `lan.network` and contains `podman network rm systemd-lan`
- **THEN** planning succeeds

## ADDED Requirements

### Requirement: Network and volume restart propagation
Dependency-driven restart classification SHALL NOT propagate from a `.volume`. It SHALL propagate from a `.network` only when the network is recreated (quadlet-artifacts/Network recreation), with reason `restart required because <network> is recreated`, so the plan shows exactly the consumer restarts that apply performs.

#### Scenario: Recreated network restarts its consumer
- **WHEN** the `[Network]` settings of `lan.network` change and the unchanged `app.container` names it in `Network=`
- **THEN** `app.container` is classified restart with reason `restart required because lan.network is recreated`

#### Scenario: Network edit without recreation
- **WHEN** only a comment in `lan.network` changes and `app.container` names it in `Network=`
- **THEN** `app.container` stays classified no_op

#### Scenario: Changed volume
- **WHEN** `gamma.volume` is classified update and the unchanged `app.container` mounts it
- **THEN** `app.container` stays classified no_op
