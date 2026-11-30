## ADDED Requirements

### Requirement: Socket changes restart no dependents
A socket that is created or changed SHALL NOT make an object that depends on it restart under reconciliation Dependency-driven restart classification; Socket start and restart sequence alone decides what happens to the service the socket activates. A dependent that is otherwise unchanged SHALL stay no_op, and apply SHALL report no restart for it. Other dependencies of that object SHALL still trigger a restart.

#### Scenario: Socket changes while its service runs
- **WHEN** `app.socket` changes, the unchanged `app.container` names it in `Sockets=` and `After=`, and `app.service` is active
- **THEN** the `app.container` entry has action `no_op`, the plan summary counts one update and no restart, and apply reports no `restarted` event for `app.container`

#### Scenario: Socket changes while its service is inactive
- **WHEN** `app.socket` changes, the unchanged `app.container` names it in `Sockets=`, and `app.service` is inactive
- **THEN** the `app.container` entry has action `no_op` and apply reports no `restarted` event for it

#### Scenario: Socket added to an unchanged container
- **WHEN** `app.socket` is newly added and the unchanged `app.container` names it in `Wants=`
- **THEN** the `app.container` entry has action `no_op`

#### Scenario: Changed config still restarts the consumer
- **WHEN** `app.socket` and the config file `/etc/app/env` both change, and the unchanged `app.container` names both
- **THEN** the `app.container` entry has action `restart` with reason `restart required because /etc/app/env changed`
