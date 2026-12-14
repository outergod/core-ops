# host-agent Specification

## Purpose

Defines how core-ops runs unattended on a host under systemd through the `core-ops agent` subcommand and its shipped service and timer units, and the audit trail (journald events and audit record files) that reconciling commands produce.

## Requirements

### Requirement: Agent Single Run
`core-ops agent` SHALL perform at most one reconciliation run and then exit. It SHALL take no repository or ref arguments; it SHALL reconcile the repository and requested ref persisted in the status snapshot by `core-ops init`, using the same reconciliation as `core-ops apply` without `--source-repo`. It SHALL NOT offer `--json`, `--verbose` or rollback options.

#### Scenario: Initialized host
- **WHEN** the status snapshot records repository `R` and ref `main` and the operator runs `core-ops agent`
- **THEN** core-ops reconciles the host against `R` at `main` once and exits

#### Scenario: Repository arguments are not accepted
- **WHEN** the operator runs `core-ops agent --repo R`
- **THEN** argument parsing fails because the agent has no repository flag

### Requirement: Agent Configuration
`core-ops agent` SHALL accept `--quadlet-dir`, `--systemd-unit-dir`, `--host`, `--audit-dir`, `--state-file`, `--lock-path` and `--no-reload`. When a flag is absent the agent SHALL fall back to `CORE_OPS_QUADLET_DIR`, `CORE_OPS_SYSTEMD_UNIT_DIR`, `CORE_OPS_HOST`, `CORE_OPS_AUDIT_DIR`, `CORE_OPS_STATE_FILE` and `CORE_OPS_LOCK_PATH` respectively; a flag SHALL take precedence over its variable.

#### Scenario: Defaults
- **WHEN** `core-ops agent` runs with no flags and none of the variables set
- **THEN** it uses `/etc/containers/systemd/core-ops` as Quadlet directory, `/etc/systemd/system` as systemd unit directory, `/var/lib/core-ops/status.json` as status snapshot path and `/run/core-ops/agent.lock` as lock file, writes no audit record files, and reloads systemd after applying changes

#### Scenario: Environment override from a drop-in
- **WHEN** a service drop-in sets `Environment=CORE_OPS_QUADLET_DIR=/srv/quadlets` and no `--quadlet-dir` flag is given
- **THEN** the agent reconciles Quadlet files in `/srv/quadlets`

#### Scenario: Flag wins over environment
- **WHEN** `CORE_OPS_LOCK_PATH=/tmp/a.lock` is set and the agent runs with `--lock-path /tmp/b.lock`
- **THEN** the agent uses `/tmp/b.lock` as its lock file

#### Scenario: Skip daemon reload
- **WHEN** the agent runs with `--no-reload`
- **THEN** it does not run a systemd daemon-reload after applying changes

### Requirement: Uninitialized Agent Exits Cleanly
When the status snapshot does not exist, `core-ops agent` SHALL exit with status 0 without reconciling, without taking the run lock, without printing to stdout and without emitting an audit event. It SHALL log `core-ops agent: not initialized, exiting cleanly` at info level.

#### Scenario: No status snapshot
- **WHEN** `core-ops agent` runs on a host where `core-ops init` was never run
- **THEN** the process exits 0, stdout is empty and no Quadlet or unit file is changed

#### Scenario: Not initialized under systemd
- **WHEN** `core-ops.service` runs on a host where `core-ops init` was never run
- **THEN** the journal for the unit contains `core-ops agent: not initialized, exiting cleanly`

### Requirement: Detached Agent Skips Reconciliation
When the status snapshot has `detached` `true`, `core-ops agent` SHALL NOT reconcile, take the run lock, change managed units or modify the status snapshot. It SHALL print `controller is detached at revision <rev>; apply and agent reconciliation are paused until re-attached via 'core-ops init <repository> <ref> --force'` to stdout, where `<rev>` is the last applied revision or `unknown`, and exit with status 0.

#### Scenario: Detached state
- **WHEN** the status snapshot has `detached` `true` with last applied revision `abc123` and `core-ops agent` runs
- **THEN** stdout names revision `abc123`, the process exits 0 and no reconciliation is attempted

#### Scenario: Detached without applied revision
- **WHEN** the status snapshot has `detached` `true` and records no applied revision
- **THEN** the printed message names revision `unknown`

### Requirement: Corrupt State Fails Agent Run
When the status snapshot exists but cannot be parsed, `core-ops agent` SHALL fail with exit status 1 and the stderr diagnostic `state file at <path> is corrupt or unreadable; run 'core-ops init <repository> <ref> --force' to recover`. When the file exists but cannot be read, it SHALL fail with exit status 1 and a `state io error` diagnostic. In both cases it SHALL NOT reconcile or take the run lock.

#### Scenario: Unparseable status snapshot
- **WHEN** the status snapshot contains `not valid json` and `core-ops agent` runs
- **THEN** the process exits 1 and the diagnostic contains `corrupt`, the status snapshot path and `--force`

#### Scenario: Unreadable status snapshot
- **WHEN** the status snapshot exists but the agent lacks permission to read it
- **THEN** the process exits 1 with a diagnostic containing `state io error`

### Requirement: Agent Run Outcome
When a reconciliation run completes, `core-ops agent` SHALL print the default human apply report to stdout once the run has finished (not streamed) and exit with status 0 if the run outcome is success and status 1 if it is failure. When the run aborts with an error before producing an outcome, the agent SHALL print the error diagnostic to stderr and exit with status 1.

#### Scenario: Successful run
- **WHEN** an agent run converges the host
- **THEN** stdout contains the apply report and the process exits 0

#### Scenario: Failed verification
- **WHEN** an agent run applies changes but verification of a unit fails
- **THEN** stdout contains the apply report and the process exits 1

#### Scenario: Aborted run
- **WHEN** the desired state cannot be loaded from the persisted repository
- **THEN** stderr contains the diagnostic and the process exits 1

### Requirement: Systemd Service Unit
The repository SHALL ship `systemd/core-ops.service`, a `Type=oneshot` unit whose `ExecStart` is `/usr/local/bin/core-ops agent` with no repository or ref arguments. The path SHALL be the binary install path documented in the README. The unit SHALL want and be ordered after `network-online.target`, SHALL be installable into `multi-user.target`, and SHALL carry commented-out `Environment=` examples for `CORE_OPS_QUADLET_DIR`, `CORE_OPS_STATE_FILE` and `CORE_OPS_AUDIT_DIR`.

#### Scenario: Service invocation
- **WHEN** systemd starts `core-ops.service`
- **THEN** it runs `/usr/local/bin/core-ops agent` once and the unit becomes inactive when the run exits

#### Scenario: No repository flags in the unit
- **WHEN** `systemd/core-ops.service` is inspected
- **THEN** it does not contain `--repo` or `--rev` and its `ExecStart` invokes `core-ops agent`

#### Scenario: Unit matches the documented install path
- **WHEN** the README's binary installation command is `install -m 0755 core-ops-linux-<arch> /usr/local/bin/core-ops`
- **THEN** the `ExecStart` of `systemd/core-ops.service` runs that same path

### Requirement: Systemd Timer Unit
The repository SHALL ship `systemd/core-ops.timer`, which activates `core-ops.service` 5 minutes after boot (`OnBootSec=5min`) and 5 minutes after the service was last activated (`OnUnitActiveSec=5min`), with `Persistent=true`, and SHALL be installable into `timers.target`.

#### Scenario: Scheduled runs
- **WHEN** `core-ops.timer` is enabled and the host has been up for 5 minutes
- **THEN** systemd starts `core-ops.service`, and starts it again 5 minutes after each activation

### Requirement: Journald Audit Sink
When the process's stderr is connected to the systemd journal, core-ops SHALL send log records at info level and above, including audit events, to journald. When stderr is not connected to the journal, audit events SHALL be discarded and SHALL NOT cause the command to fail.

#### Scenario: Running under systemd
- **WHEN** `core-ops agent` runs as `core-ops.service`
- **THEN** its audit event appears in `journalctl -u core-ops.service`

#### Scenario: Running outside the journal
- **WHEN** `core-ops plan` runs without `--audit-dir` in a terminal whose stderr is not the journal
- **THEN** the audit event is not written anywhere and the command's outcome is unaffected

### Requirement: Audit Event Emission
`core-ops plan`, `core-ops apply` and `core-ops agent` SHALL each emit one audit event per run that produces a plan or apply outcome, as a single-line JSON object in the journal message. Runs that abort with an error before producing an outcome SHALL NOT emit an audit event; their error is reported only as a stderr diagnostic.

#### Scenario: Completed agent run
- **WHEN** an agent run completes with outcome success or failure
- **THEN** exactly one audit event JSON object is emitted for that run

#### Scenario: Aborted run
- **WHEN** an agent run aborts because the run lock is held or the repository cannot be loaded
- **THEN** no audit event is emitted

### Requirement: Audit Event Fields
Each audit event JSON object SHALL contain the keys `run_id`, `plan_id`, `plan_summary`, `action_count`, `status`, `failure_class`, `failed_artifacts`, `failure_reason`, `summary`, `controller_version`, `controller_revision`, `desired_repository`, `desired_requested_ref`, `desired_observed_revision`, `reconciliation_generation`, `reconciliation_status`, `attempted_revision` and `applied_revision`, with `null` for absent values.

#### Scenario: Successful run event
- **WHEN** a run with id `run:test`, a plan `plan:test` with 1 action and summary `converged` succeeds
- **THEN** the event contains `"run_id":"run:test"`, `"plan_summary":"plan plan:test with 1 actions"`, `"action_count":1`, `"status":"success"`, `"summary":"converged"`, `"failure_class":null` and `"failed_artifacts":[]`

### Requirement: Failed Run Audit Event
For a run whose outcome is failure, the audit event SHALL set `status` to `failure`, `failure_class` to the run's failure class, `failed_artifacts` to the targets whose verification failed, and `failure_reason` to the run summary. Failed `apply` and `agent` outcomes SHALL carry `failure_class` `verify`. For successful runs `failure_class` and `failure_reason` SHALL be `null`.

#### Scenario: Verification failure
- **WHEN** a run fails with summary `verification failed`, `alpha.container` failed verification and `beta.socket` passed
- **THEN** the event contains `"status":"failure"`, `"failure_class":"verify"`, `"failed_artifacts":["alpha.container"]` and `"failure_reason":"verification failed"`

### Requirement: Audit Event Provenance
Audit events from `core-ops agent` and init'd `core-ops apply` SHALL populate the controller, desired-state and reconciliation provenance fields from the status snapshot as re-read after the run, leaving them `null` if it cannot be read. Events from `core-ops plan` (init'd or stateless) and from `apply --force-no-state` SHALL leave all of those fields `null`.

#### Scenario: Agent event after success
- **WHEN** an agent run succeeds and the status snapshot now records generation `3`, status `success` and applied revision `abc123`
- **THEN** the event contains `"reconciliation_generation":3`, `"reconciliation_status":"success"` and `"applied_revision":"abc123"`

#### Scenario: Plan event
- **WHEN** `core-ops plan` emits its audit event
- **THEN** `controller_version`, `desired_repository`, `reconciliation_generation` and `reconciliation_status` are `null`

### Requirement: Stateless Apply Audit Provenance
Audit events from `core-ops apply --source-repo` SHALL carry the path-based repository and ref as `desired_repository` and `desired_requested_ref`, the evaluated revision as `desired_observed_revision` and `attempted_revision`, `reconciliation_generation` `1`, `reconciliation_status` `success` or `failed` per the run outcome, `applied_revision` equal to the evaluated revision only on success, and `null` controller version and revision.

#### Scenario: Successful stateless apply
- **WHEN** `core-ops apply --source-repo P --host H` succeeds at evaluated revision `r1`
- **THEN** the event contains `"reconciliation_generation":1`, `"reconciliation_status":"success"`, `"applied_revision":"r1"` and `"controller_version":null`

#### Scenario: Failed stateless apply
- **WHEN** `core-ops apply --source-repo P --host H` fails at evaluated revision `r1`
- **THEN** the event contains `"reconciliation_status":"failed"`, `"attempted_revision":"r1"` and `"applied_revision":null`

#### Scenario: Failed stateless apply of a dirty working tree
- **WHEN** `core-ops apply --source-repo P --host H` fails and `P` is a Git working tree with uncommitted changes
- **THEN** the event has `"reconciliation_status":"failed"`, `"attempted_revision":"(stateless+dirty)"` and `"applied_revision":null`

### Requirement: Audit Event Journal Target
Each audit event SHALL be logged with journal `TARGET` field `audit.mount` when its summary contains `mount`, otherwise `audit.provenance` when the event carries reconciliation provenance, otherwise `audit`.

#### Scenario: Mount summary
- **WHEN** `core-ops plan` finds changes to mount-backed workloads and its event summary is `planned mount-backed changes`
- **THEN** the event is logged with `TARGET=audit.mount`

#### Scenario: Agent event
- **WHEN** an agent run with summary `converged` emits its audit event
- **THEN** it is logged with `TARGET=audit.provenance`

#### Scenario: Plan event
- **WHEN** `core-ops plan` emits an audit event whose summary does not contain `mount`
- **THEN** it is logged with `TARGET=audit`

### Requirement: Audit Record Files
When `plan` or `apply` is given `--audit-dir`, or `agent` is given an audit directory by flag or `CORE_OPS_AUDIT_DIR`, and the run produces an outcome, core-ops SHALL create the directory if missing and write `audit:<run_id>.log` containing the lines `record audit:<run_id>`, `run <run_id>`, the plan summary, and `diffs <n>`, `actions <n>` and `verification <n>` counts. Failing to write it SHALL fail the command. Without an audit directory no record file SHALL be written.

#### Scenario: No audit directory
- **WHEN** `core-ops plan` runs without `--audit-dir`
- **THEN** the plan is printed to stdout, the audit event goes only to the journal, and no audit record file is written

#### Scenario: Agent with audit directory
- **WHEN** an agent run with id `run:plan:abc123:none` completes with `CORE_OPS_AUDIT_DIR=/var/log/core-ops`
- **THEN** `/var/log/core-ops/audit:run:plan:abc123:none.log` exists and starts with `record audit:run:plan:abc123:none`

#### Scenario: Plan announces the record
- **WHEN** `core-ops plan --audit-dir D` runs without `--json`
- **THEN** stdout contains a line `audit <path>` naming the written record, and with `--json` no such line is printed

### Requirement: Stateless Audit Directory
Stateless `plan` and `apply` (`--source-repo`) SHALL honor an explicit `--audit-dir <DIR>` exactly as init'd mode does, writing the audit record to `<DIR>`. Without `--audit-dir` they SHALL write no audit record file. Stateless `explain` SHALL write no audit record.

#### Scenario: Stateless plan with an audit directory
- **WHEN** `core-ops plan --source-repo ./repo --host h1 --audit-dir ./audit` succeeds
- **THEN** `./audit` contains at least one audit record and the status snapshot is untouched

### Requirement: Agent Convergence Summary File
When a completed `core-ops agent` run has an audit directory, it SHALL also write `convergence-<desired_revision>.log` with `key=value` lines `scope`, `status`, `attempt_count`, `affected_objects`, `completed_actions`, `failed_actions` and `can_continue`, list values comma-separated.

#### Scenario: Convergence summary written
- **WHEN** an agent run against desired revision `abc123` completes with an audit directory configured
- **THEN** the directory contains `convergence-abc123.log` with lines beginning `scope=`, `status=` and `attempt_count=`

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
