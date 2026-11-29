# Spec Delta

## MODIFIED Requirements

### Requirement: Runtime recovery starts
Before executing a plan, `apply` and `agent` SHALL verify desired state against the host and add a start action for every desired artifact that failed runtime verification (for example, its runtime unit is inactive or absent), unless the plan already starts, restarts or stops it. Config files, socket drop-ins and templates SHALL NOT be recovery targets. Since a new artifact has no observed unit yet, this also starts newly added volumes, socket-activated containers and automount-backed mounts.

#### Scenario: Converged file but stopped unit
- **WHEN** `alpha.container` on disk already matches desired state but `alpha.service` is inactive
- **THEN** apply runs `systemctl start alpha.service` and the run reports converged

#### Scenario: New volume is started once
- **WHEN** `gamma.volume` is added and `core-ops apply` runs
- **THEN** apply writes it, reloads systemd and runs `systemctl start gamma-volume.service`

#### Scenario: New template is not recovered
- **WHEN** `site-build@.container` is added and `core-ops apply` runs
- **THEN** apply adds no start action for `site-build@.container` or `site-build@.service`

### Requirement: Dependency-driven restart classification
A no_op object SHALL be reclassified restart, with reason `restart required because <dependency> changed`, when a dependency is classified create, update, replace or restart; this propagates in dependency order. A no_op object whose desired contents reference a deleted config path (`EnvironmentFile=` path, or `Volume=` source equal to it or a parent) SHALL become restart with reason `restart required because <path> was removed`. Runtime state SHALL NOT affect either rule. Templates are exempt.

#### Scenario: Changed config restarts its unchanged consumer
- **WHEN** a config object is classified update and an unchanged unit depends on it
- **THEN** the unit is classified restart and its reason names the config object

#### Scenario: Deleted config restarts its consumer without baseline
- **WHEN** a config path is deleted, no baseline exists, and an unchanged unit's contents still reference the path through `EnvironmentFile=`
- **THEN** the unit is classified restart with a reason naming the removed path

#### Scenario: Template depending on a changed config
- **WHEN** a config object is classified update and the unchanged template `site-build@.container` depends on it
- **THEN** `site-build@.container` stays classified no_op, and its running instances are reported as defined by unit-activation/Config changes reach template instances

### Requirement: Deferred unit activation
Apply SHALL execute path preparation, write, remove, stop and reload actions in plan order. After all of them, it SHALL execute start and restart actions in plan order against the runtime unit (for example `alpha.container` becomes `alpha.service`). An instance target is a unit name, used as is; its restart SHALL NOT wait for startup. A start action SHALL be skipped when an earlier start or restart in the run named the same target.

#### Scenario: Start runs after file writes
- **WHEN** a plan writes two quadlet files and starts both units
- **THEN** both files are written before either `systemctl start` call runs

#### Scenario: Instance restart runs after the template write
- **WHEN** `core-ops apply --restart-instances` rewrites `site-build@.container` and restarts its running instance `site-build@main.service`
- **THEN** the template is written and systemd reloaded before `systemctl restart --no-block site-build@main.service` runs, and apply does not wait for the instance to finish starting

#### Scenario: Instance stop runs before the template is removed
- **WHEN** a plan removes `site-build@.container` and stops its running instance `site-build@main.service`
- **THEN** `systemctl stop site-build@main.service` runs before the file is deleted and systemd reloaded

### Requirement: Post-apply verification
After execution, apply SHALL re-read observed state and verify every desired workload except config files, socket drop-ins and templates through its runtime unit. An active unit SHALL pass. A missing or inactive unit SHALL fail with a detail such as `unit not found` or `unit not active: <state>`. Kind-specific acceptance rules SHALL be applied on top of this check.

#### Scenario: Unit stays inactive
- **WHEN** `alpha.service` is still inactive after execution
- **THEN** verification records a failure for it with detail `unit not active: Inactive`

#### Scenario: Template without running instances
- **WHEN** `site-build@.container` is desired and none of its instances runs after execution
- **THEN** verification records no failure for it and the template does not prevent convergence
