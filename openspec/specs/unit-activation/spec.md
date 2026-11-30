# unit-activation Specification

## Purpose

Decides when core-ops makes the units it manages active. It covers which units core-ops starts, stops or restarts when an artifact is created, changed or removed, and which units it leaves for something else to activate, such as template instances and on-demand units. It also covers how core-ops finds and judges the runtime state of units it does not start itself, and how units are enabled.

## Requirements

### Requirement: Template unit recognition
core-ops SHALL treat a unit file as a template when its file name without the final extension ends in `@`, for example `site-build@.container` or `backup@.timer`. Config payloads and socket drop-in files SHALL never be templates. A unit file with text after the `@`, such as `site-build@main.container`, SHALL be an ordinary unit.

#### Scenario: Template quadlet
- **WHEN** desired state contains `site-build@.container`
- **THEN** core-ops treats it as a template whose template unit is `site-build@.service`

#### Scenario: Template volume
- **WHEN** desired state contains `cache@.volume`
- **THEN** core-ops treats it as a template whose template unit is `cache-volume@.service`

#### Scenario: Instance-named quadlet is ordinary
- **WHEN** desired state contains `site-build@main.container`
- **THEN** core-ops manages it as an ordinary container whose runtime unit `site-build@main.service` is started on create

### Requirement: Template activation guard
core-ops SHALL NOT start, stop or restart a template unit, whichever rule would otherwise schedule it, including the lifecycle on create, change or removal, socket activation, config-driven restarts, runtime recovery and the service stops before a managed mount is removed. A created or changed template SHALL get only its file write and a daemon-reload.

#### Scenario: New template quadlet
- **WHEN** `site-build@.container` is added to desired state and `core-ops apply` runs
- **THEN** apply writes the file and reloads systemd, runs no `systemctl start site-build@.service`, and units later in the plan are applied

#### Scenario: Changed template quadlet
- **WHEN** the desired contents of `site-build@.container` differ from the file on the host
- **THEN** the plan rewrites the file and reloads systemd, and contains no start, stop or restart of `site-build@.service`

#### Scenario: Config consumed by a template changes
- **WHEN** `/etc/site-build/env` changes and `site-build@.container` declares `EnvironmentFile=/etc/site-build/env`
- **THEN** the plan contains no restart of `site-build@.service`, and running instances are handled as in Config changes reach template instances

### Requirement: Templates are never queried
Observation, planning, verification and runtime recovery SHALL NOT query the systemd state of a template unit. A template file in the Quadlet or systemd unit directory, whether desired or not, SHALL NOT make `plan`, `apply`, `explain` or `agent` fail.

#### Scenario: Desired template on the host
- **WHEN** `site-build@.container` is installed and desired, and `core-ops plan` runs
- **THEN** the plan succeeds, lists `container/site-build@.container` as unchanged, and no `systemctl show site-build@.service` runs

#### Scenario: Template residue after removal from the source
- **WHEN** `/etc/containers/systemd/site-build@.container` is on the host, no selected service provides it, and `core-ops plan` runs
- **THEN** the plan succeeds and contains a delete entry for `container/site-build@.container`

#### Scenario: Host left behind by an earlier failed apply
- **WHEN** an earlier core-ops version installed `site-build@.container` and failed to start `site-build@.service`, and `core-ops apply` runs with the template still desired
- **THEN** apply succeeds without starting or querying `site-build@.service` and reports converged once the other units are active

### Requirement: Running template instance discovery
core-ops SHALL find a template's running instances by listing loaded units that match `<prefix>@*.<type>`, where `<prefix>@.<type>` is the template unit, and never by querying the template. An instance SHALL count as running when its active state is `active`, `activating` or `reloading`. Only templates observed on the host SHALL be listed, except volume templates, which are never listed: like volumes, their instances get no instance actions.

#### Scenario: Run-once instance in progress
- **WHEN** `site-build@main.service` is a oneshot unit in state `activating` and `site-build@.container` is installed
- **THEN** `site-build@main.service` counts as a running instance of `site-build@.container`

#### Scenario: Finished instance
- **WHEN** `site-build@old.service` has exited and is `inactive`
- **THEN** it does not count as a running instance

#### Scenario: Network template instance
- **WHEN** `lan@.network` is installed and `lan-network@main.service` is active
- **THEN** `lan-network@main.service` counts as a running instance of `lan@.network`

#### Scenario: Volume template is not listed
- **WHEN** `cache@.volume` is installed and `cache-volume@main.service` is active
- **THEN** core-ops does not list instances of `cache@.volume`, and no plan stops or restarts `cache-volume@main.service`

### Requirement: Instance with its own unit file
A unit matching a template's instance pattern SHALL count as an instance of that template only when systemd loaded it from the template, as reported by the unit's `FragmentPath`. A unit with its own unit file SHALL NOT count, whether or not core-ops manages that file.

#### Scenario: Ordinary container next to its template
- **WHEN** `site-build@.container` and `site-build@main.container` are both installed and `site-build@main.service` is active
- **THEN** `site-build@main.service` is not listed as an instance of `site-build@.container`, and no template change stops or restarts it

#### Scenario: Independently installed unit
- **WHEN** core-ops manages `backup@.timer`, and `backup@daily.timer` is installed outside core-ops and active
- **THEN** `backup@daily.timer` is not listed as an instance, and removing `backup@.timer` does not stop it

### Requirement: Instance discovery failure is not fatal
When listing a template's instances fails, core-ops SHALL log a warning naming the template and the error, SHALL continue as if the template had no running instances, and SHALL NOT fail the command because of it.

#### Scenario: Listing fails
- **WHEN** `systemctl list-units` for `site-build@*.service` exits non-zero during `core-ops plan`
- **THEN** the plan succeeds, a warning naming `site-build@.container` is logged, and the template's entry lists no instances

### Requirement: Template instances are not managed objects
Template instances SHALL NOT become managed objects. They SHALL NOT appear as plan entries, be verified, be recovery targets or count toward plan or apply summaries. core-ops SHALL stop or restart an instance only as defined for template change and removal.

#### Scenario: Instance stopped externally
- **WHEN** `site-build@main.service` was running, is stopped by an operator, and `core-ops apply` runs with no source changes
- **THEN** apply starts no instance, the plan has no entry for `site-build@main.service`, and the run reports converged

### Requirement: Changed template keeps running instances by default
When a template's contents change and instance restarts are not requested, core-ops SHALL leave its running instances untouched, so they keep the old definition until their next start. `plan` SHALL report each such instance as keeping the old definition. `apply` and `agent` SHALL log `instance <unit> keeps the old definition of <template> until its next start` at info level for each.

#### Scenario: Template changes while an instance runs
- **WHEN** `site-build@.container` changes, `site-build@main.service` is running, and `core-ops plan` runs without `--restart-instances`
- **THEN** the plan rewrites the template and reloads systemd, contains no action for `site-build@main.service`, and reports that `site-build@main.service` keeps the old definition until its next start

### Requirement: Opt-in restart of template instances
With `--restart-instances`, `apply` SHALL restart each running instance of every changed template after the template is rewritten and systemd reloaded, queuing each restart without waiting for the instance to finish starting, and `plan` SHALL report those instances as to be restarted without restarting them. The flag SHALL be off by default and SHALL affect no other unit and no template that is created, removed, or unchanged with no referenced config change.

#### Scenario: Apply restarts running instances
- **WHEN** `site-build@.container` changes, `site-build@main.service` is running, and `core-ops apply --restart-instances` runs
- **THEN** apply rewrites the template, reloads systemd, then runs `systemctl restart --no-block site-build@main.service`

#### Scenario: Plan previews the restart
- **WHEN** the same host is planned with `core-ops plan --restart-instances`
- **THEN** the plan reports `site-build@main.service` as to be restarted and no unit is restarted

#### Scenario: Unchanged template
- **WHEN** `site-build@.container` is unchanged, `site-build@main.service` is running, and `core-ops apply --restart-instances` runs
- **THEN** no restart of `site-build@main.service` runs

### Requirement: Config changes reach template instances
When a managed config file that a desired template references, as defined in reconciliation/Config change restarts active consumers, is added, changed or removed, the template's running instances SHALL be handled as for a changed template: kept and reported by default, restarted with `--restart-instances` after the config file is written. Each instance SHALL be restarted at most once per plan.

#### Scenario: Config changes while an instance runs
- **WHEN** `/etc/site-build/env` changes, the unchanged `site-build@.container` declares `EnvironmentFile=/etc/site-build/env`, `site-build@main.service` is running, and `core-ops plan` runs
- **THEN** the plan reports that `site-build@main.service` keeps the old definition until its next start, and contains no action for it

#### Scenario: Config change with restart opt-in
- **WHEN** the same change is applied with `core-ops apply --restart-instances`
- **THEN** apply writes `/etc/site-build/env`, then runs `systemctl restart --no-block site-build@main.service`

#### Scenario: Template and its config change together
- **WHEN** `site-build@.container` and its `/etc/site-build/env` both change, `site-build@main.service` is running, and `core-ops apply --restart-instances` runs
- **THEN** apply restarts `site-build@main.service` exactly once

### Requirement: Template removal stops running instances
For a template present on the host but absent from desired state, the plan SHALL stop each running instance, then delete the template file and run a daemon-reload. Instances that are not running SHALL NOT be stopped. The plan SHALL report each instance it stops.

#### Scenario: Remove a template with a running instance
- **WHEN** `site-build@.container` is no longer desired and `site-build@main.service` is running
- **THEN** apply runs `systemctl stop site-build@main.service`, then deletes `site-build@.container` and reloads systemd, and never stops `site-build@.service`

#### Scenario: Remove a template without running instances
- **WHEN** `site-build@.container` is no longer desired and no instance is running
- **THEN** the plan deletes the file and reloads systemd and contains no stop action

### Requirement: On-demand unit recognition
The runtime unit of a desired `.container` SHALL be on-demand when the quadlet's `[X-CoreOps]` section sets `Activation=on-demand`, or when a desired `.timer` or `.path` that is not a template names it as its target: the last `Unit=` assignment in the unit's `[Timer]` or `[Path]` section, else `<stem>.service`. Assignments allow whitespace around `=`, and comment lines are skipped. A target that is not the runtime unit of a desired `.container` SHALL be ignored.

#### Scenario: Timer names its service
- **WHEN** `site-fetch.timer` contains `Unit=site-fetch.service` and `site-fetch.container` is desired
- **THEN** `site-fetch.service` is on-demand

#### Scenario: Timer without Unit=
- **WHEN** `backup.timer` has no `Unit=` and `backup.container` is desired
- **THEN** `backup.service` is on-demand

#### Scenario: Path unit
- **WHEN** `inbox.path` contains `Unit = import.service` and `import.container` is desired
- **THEN** `import.service` is on-demand

#### Scenario: Explicit marker
- **WHEN** `site-deploy.container` contains `[X-CoreOps]` with `Activation=on-demand` and no timer or path names it
- **THEN** `site-deploy.service` is on-demand

#### Scenario: Template timer
- **WHEN** `backup@.timer` is desired and `backup.container` is desired
- **THEN** `backup.service` is not on-demand because of `backup@.timer`

#### Scenario: Timer target outside desired state
- **WHEN** `site-fetch.timer` names `site-build@main.service`
- **THEN** no managed unit becomes on-demand and the plan does not fail

### Requirement: Activation marker validation
`Activation=` in an `[X-CoreOps]` section SHALL accept only the value `on-demand`, and SHALL appear only in `.container` quadlets. Any other value SHALL fail the load with `unsupported X-CoreOps Activation value in <unit>: <value>`; the key in any other unit SHALL fail the load with `X-CoreOps Activation is supported only in .container quadlets: <unit>`. Other `[X-CoreOps]` keys in quadlets SHALL keep their current handling.

#### Scenario: Unknown value
- **WHEN** `site-deploy.container` contains `[X-CoreOps]` with `Activation=lazy`
- **THEN** the load fails with `unsupported X-CoreOps Activation value in site-deploy.container: lazy`

#### Scenario: Marker on a volume
- **WHEN** `cache.volume` contains `[X-CoreOps]` with `Activation=on-demand`
- **THEN** the load fails with `X-CoreOps Activation is supported only in .container quadlets: cache.volume`

### Requirement: On-demand activation guard
core-ops SHALL NOT start or restart an on-demand unit, whichever rule would otherwise schedule it, including the lifecycle on create and change, config-driven restarts, the service start for a created socket, and runtime recovery. The one exception is the socket service pass, which starts again a service that the same plan stopped for a socket start or restart. An on-demand unit SHALL still be stopped when its quadlet is removed and when a socket start or restart requires it.

#### Scenario: New timer-driven container
- **WHEN** `site-fetch.container` and `site-fetch.timer` (`Unit=site-fetch.service`) are added and `core-ops apply` runs
- **THEN** apply writes both files, reloads systemd, starts `site-fetch.timer`, and runs no `systemctl start site-fetch.service`

#### Scenario: Changed on-demand container
- **WHEN** the desired contents of the on-demand `site-deploy.container` differ from the file on the host
- **THEN** the plan rewrites it and reloads systemd, and contains no start or restart of `site-deploy.service`

#### Scenario: Config change while an on-demand unit runs
- **WHEN** `/etc/site-fetch/env` changes, the on-demand `site-fetch.container` declares `EnvironmentFile=/etc/site-fetch/env`, and `site-fetch.service` is active
- **THEN** the plan contains no restart of `site-fetch.service`; the next activation reads the new file

#### Scenario: Socket change while an on-demand service runs
- **WHEN** `app.socket` changes, the active `app.service` is on-demand, and `core-ops apply` runs
- **THEN** apply stops `app.service`, restarts `app.socket` and starts `app.service` again

#### Scenario: Removed on-demand container
- **WHEN** `site-deploy.container` is no longer desired
- **THEN** the plan stops `site-deploy.service`, then removes the file and reloads systemd

### Requirement: On-demand unit health
Verification SHALL pass an on-demand unit when systemd loaded it and its last run succeeded (`Result=success`), whatever its active state. It SHALL fail with `unit not found` when the unit is not loaded, and with `last run failed: <result>` otherwise. A failed on-demand unit SHALL NOT be classified `recover`: the plan classifies it `no_op` with reason `on-demand unit's last run failed: <result>`, and apply reports the run as not converged.

#### Scenario: Successful run left the unit inactive
- **WHEN** the on-demand `site-fetch.service` is `inactive` with `Result=success` and `core-ops apply` runs with no source changes
- **THEN** apply starts nothing and reports converged

#### Scenario: Never run
- **WHEN** `site-fetch.service` was just created, is loaded and has never run
- **THEN** verification passes for `site-fetch.container`

#### Scenario: Run in progress
- **WHEN** the on-demand `site-fetch.service` is `activating` with `Result=success`
- **THEN** verification passes for `site-fetch.container`

#### Scenario: Last run failed
- **WHEN** the on-demand `site-deploy.service` is `failed` with `Result=exit-code` and `core-ops apply` runs
- **THEN** apply runs no `systemctl start site-deploy.service`, verification fails for `site-deploy.container` with `last run failed: exit-code`, and the outcome is not converged

#### Scenario: Plan shows the failed run
- **WHEN** the same host is planned
- **THEN** the entry for `site-deploy.container` is `no_op` with reason `on-demand unit's last run failed: exit-code`, and the plan contains no start
