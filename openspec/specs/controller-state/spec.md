# controller-state Specification

## Purpose

Defines the controller state core-ops persists on each host and how commands use it. This covers the status snapshot and its provenance fields, the `init` and `status` commands, the controller lifecycle including Detached mode, and the init'd versus stateless operating modes.

## Requirements

### Requirement: Canonical Status Snapshot
The controller SHALL keep its persisted provenance in one JSON file, the status snapshot. Each snapshot SHALL contain the top-level fields `schema_version`, `controller`, `desired_state`, `reconciliation`, and `detached` together. Other surfaces that expose persisted provenance (the `status` command and audit events) SHALL read this file and SHALL NOT keep their own persisted provenance.

#### Scenario: Snapshot exposes all provenance domains together
- **WHEN** an `apply` run completes against an initialized host
- **THEN** the status snapshot contains `schema_version`, `controller`, `desired_state`, `reconciliation`, and `detached` in one JSON object

#### Scenario: Comparing two snapshots attributes a difference
- **WHEN** an operator compares two status snapshots that differ only in `controller.version`
- **THEN** `desired_state.last_observed_revision` and `reconciliation.status` are equal across both, so the difference comes from the controller build

### Requirement: Status Snapshot Location
The status snapshot path SHALL default to `/var/lib/core-ops/status.json`. The `CORE_OPS_STATE_FILE` environment variable SHALL override the default for every command. The `--state-file <PATH>` option of `init`, `apply`, `agent`, and `status` SHALL override both. `plan` and `explain` have no `--state-file` option and SHALL resolve the path from `CORE_OPS_STATE_FILE` or the default.

#### Scenario: Default path
- **WHEN** neither `--state-file` nor `CORE_OPS_STATE_FILE` is given
- **THEN** commands read and write `/var/lib/core-ops/status.json`

#### Scenario: Environment override
- **WHEN** `CORE_OPS_STATE_FILE=/tmp/s/status.json` is set and `--state-file` is absent
- **THEN** commands use `/tmp/s/status.json`

### Requirement: Persisted State Files
Controller state SHALL be limited to the status snapshot plus `deterministic-state.json` in the same directory. `deterministic-state.json` holds retained applied snapshots and the latest convergence and rollback records. The status snapshot SHALL be a summary of the current state and last reconciliation outcome. It SHALL NOT contain history, journal, event, or per-target provenance fields.

#### Scenario: Summary-only snapshot
- **WHEN** a status snapshot is written
- **THEN** it has no `history`, `journal`, `events`, `targets`, or `desired_state_by_target` field

#### Scenario: Retained-snapshot file lives beside the status snapshot
- **WHEN** an `apply` run with status persistence completes and produces a convergence record
- **THEN** `deterministic-state.json` is written in the directory that contains the status snapshot

### Requirement: Controller Build Provenance
The `controller` object SHALL contain `version`, `revision`, `build_time`, and `tree_state` (`clean`, `dirty`, or `unknown`). `version` SHALL default to the `Cargo.toml` package version and the other fields to build-time metadata, with `revision` and `build_time` null when the build recorded none. Each field SHALL be overridable through its `CORE_OPS_CONTROLLER_<FIELD>` environment variable (`VERSION`, `REVISION`, `BUILD_TIME`, `TREE_STATE`). Every snapshot write SHALL refresh this object.

#### Scenario: Version comes from the package version
- **WHEN** a release binary built from package version `3.0.0` writes a snapshot and `CORE_OPS_CONTROLLER_VERSION` is unset
- **THEN** `controller.version` is `"3.0.0"`

#### Scenario: Unknown tree state
- **WHEN** the tree state is neither `clean` nor `dirty`
- **THEN** `controller.tree_state` is `"unknown"`

### Requirement: Desired-State Provenance Fields
The `desired_state` object SHALL be a single host-level object with `repository`, `requested_ref`, `last_observed_revision`, `last_observed_at`, and, on snapshots written by current controllers, `layout-version` set to `"1"`. `last_observed_at` SHALL be the start time of the attempt that observed the revision, written as a decimal Unix-seconds string.

#### Scenario: Host-scoped desired state after apply
- **WHEN** an `apply` run succeeds at commit `C` for repository `R` tracking `main`
- **THEN** `desired_state` has exactly the keys `repository` (`R`), `requested_ref` (`main`), `last_observed_revision` (`C`), `last_observed_at`, and `layout-version` (`"1"`)

### Requirement: Observed Revision Is a Resolved Commit
Each `apply`, `agent`, or rollback attempt SHALL resolve the desired-state revision to a full commit hash and record it as `desired_state.last_observed_revision` before applying. `plan`, `explain`, and `status` SHALL NOT update the observed revision.

#### Scenario: Branch head is recorded as a commit
- **WHEN** `apply` runs while `main` points at commit `C`
- **THEN** `desired_state.last_observed_revision` is the full hash of `C`, not `main`

### Requirement: Reconciliation Provenance Fields
The `reconciliation` object SHALL contain `generation`, `status`, `running`, `last_attempted_revision`, `last_applied_revision`, `last_started_at`, `last_finished_at`, and `attempted_observed_divergence`. Timestamps SHALL be decimal Unix-seconds strings, or null when not yet set.

#### Scenario: Completed attempt
- **WHEN** an `apply` attempt finishes
- **THEN** `last_started_at` and `last_finished_at` are both set and `running` is `false`

### Requirement: Monotonic Reconciliation Generation
`reconciliation.generation` SHALL be `0` when no reconciliation has run. Each `apply`, `agent`, or rollback attempt that persists state SHALL set it to one more than the previous snapshot's value. That value SHALL be held from the in-progress write through the finished write of the same attempt.

#### Scenario: Two consecutive attempts
- **WHEN** a host at generation 1 runs `apply` twice
- **THEN** the snapshot shows generation 2 after the first run and generation 3 after the second

#### Scenario: Failed attempt still advances the generation
- **WHEN** an attempt at generation 2 fails
- **THEN** the snapshot shows `generation` 2 with `status` `failed`

### Requirement: Attempted Revision Equals Observed Revision
Each `apply`, `agent`, or rollback attempt SHALL record `reconciliation.last_attempted_revision` equal to the revision it observed and SHALL record `attempted_observed_divergence` as null. A snapshot whose `attempted_observed_divergence` object names the same revision as both `observed_revision` and `attempted_revision` SHALL be invalid.

#### Scenario: Attempt follows the observation
- **WHEN** `apply` observes commit `C`
- **THEN** `last_attempted_revision` is `C` and `attempted_observed_divergence` is null

### Requirement: Separate Observed, Attempted, and Applied Revisions
The snapshot SHALL report observed, attempted, and applied revisions in the separate fields `desired_state.last_observed_revision`, `reconciliation.last_attempted_revision`, and `reconciliation.last_applied_revision`, and SHALL NOT merge them into one current-revision field. A revision that was observed but not successfully applied SHALL NOT appear as `last_applied_revision`.

#### Scenario: Newer revision observed while an attempt is running
- **WHEN** an attempt for commit `N` is in progress and the previous successful attempt applied `O`
- **THEN** `last_observed_revision` and `last_attempted_revision` are `N`, `last_applied_revision` is `O`, and `status` is `in_progress`

### Requirement: Failed Attempt Preserves Last Applied Revision
When an attempt completes with a `failed` outcome, the snapshot SHALL record the failed revision as `last_attempted_revision` and keep `last_applied_revision` from the previous snapshot. Only a successful attempt SHALL set `last_applied_revision`, and it SHALL set it to the attempted revision.

#### Scenario: Failure after a success
- **WHEN** commit `A` was applied successfully, and a later attempt at commit `B` fails
- **THEN** the snapshot shows `last_observed_revision` `B`, `last_attempted_revision` `B`, `last_applied_revision` `A`, and `status` `failed`

### Requirement: Reconciliation Status Values
`reconciliation.status` SHALL be one of `never_run`, `in_progress`, `success`, or `failed`. `running` SHALL be `true` exactly when `status` is `in_progress`. `never_run` SHALL represent a host on which no reconciliation has been attempted. It SHALL be stated explicitly, not inferred from missing fields.

#### Scenario: Fresh initialization
- **WHEN** `core-ops init` writes a new snapshot
- **THEN** `status` is `never_run`, `generation` is `0`, `running` is `false`, and every revision and timestamp field in `reconciliation` is null

#### Scenario: Interrupted attempt
- **WHEN** the controller process exits during an apply after the in-progress write
- **THEN** the snapshot keeps `status` `in_progress` with `running` `true`, and the next attempt proceeds with the next generation

### Requirement: Snapshot Field Consistency
A snapshot SHALL be valid only if its reconciliation fields match its status. `never_run` requires generation 0, `running` false, and all revision, timestamp, and divergence fields null. `in_progress` requires `running` true, a start time, and no finish time. `success` requires `running` false, both timestamps, and an applied revision equal to the attempted revision. `failed` requires `running` false, both timestamps, and an attempted revision.

#### Scenario: Running flag without in-progress status
- **WHEN** a snapshot has `status` `success` and `running` `true`
- **THEN** the controller treats the snapshot as corrupt

### Requirement: Snapshot Validity Check
Before interpreting a snapshot, the controller SHALL read its `schema_version`. Only schema version `1` SHALL be supported. A snapshot SHALL be treated as corrupt if it is not complete, parseable JSON, if `schema_version` is missing or unsupported, or if any required field is missing or malformed. A missing file SHALL be treated as absent.

#### Scenario: Partial snapshot
- **WHEN** the status snapshot contains truncated JSON
- **THEN** the controller treats it as corrupt, not as a valid or absent snapshot

#### Scenario: Unsupported schema version
- **WHEN** the status snapshot declares `schema_version` 99
- **THEN** the controller treats it as corrupt

### Requirement: Atomic Snapshot Writes
The controller SHALL write each snapshot as a complete document to a temporary file in the target directory, then rename it over the status snapshot path. Readers SHALL therefore see either the previous complete snapshot or the new one. Missing parent directories SHALL be created before writing. `deterministic-state.json` SHALL be written the same way.

#### Scenario: Interrupted write
- **WHEN** a snapshot write is interrupted before the rename
- **THEN** the status snapshot path still holds the previous complete snapshot

### Requirement: Status Snapshot Persists Across Restarts
The status snapshot SHALL stay on disk and readable across controller and host restarts until a later write replaces it.

#### Scenario: Restart after success
- **WHEN** the controller restarts after a successful apply
- **THEN** `core-ops status` reports the same `last_applied_revision`, `status`, and `generation` without a new run

### Requirement: Apply and Agent Update the Status Snapshot
An init'd `apply`, or an `agent` run, that loads and plans desired state SHALL write an `in_progress` snapshot before applying changes. When the attempt runs to completion, it SHALL update `deterministic-state.json` with the convergence record and then write a `success` snapshot if the host converged or a `failed` snapshot otherwise.

#### Scenario: First apply after init
- **WHEN** `apply` succeeds on a host whose snapshot has `status` `never_run`
- **THEN** the snapshot shows `status` `success` and `generation` 1

#### Scenario: Unconverged attempt
- **WHEN** an `apply` attempt completes but a managed unit does not reach its expected state
- **THEN** the command exits 1 and the snapshot shows `status` `failed`

### Requirement: Aborted Attempts Are Not Recorded as Finished
When `apply` or `agent` fails before the `in_progress` write, for example because the repository cannot be cloned or its layout is invalid, the status snapshot SHALL be left unchanged. When the run aborts with an error after the `in_progress` write, for example because a systemd command fails, no finished snapshot SHALL be written, and the snapshot SHALL stay `in_progress` with `running` `true` until the next attempt.

#### Scenario: Desired-state load failure
- **WHEN** `apply` runs and the tracked commit has no host declaration for the selected host
- **THEN** it exits 1 and the status snapshot is byte-identical before and after the run

#### Scenario: systemd command error
- **WHEN** `apply` runs and `systemctl daemon-reload` exits non-zero
- **THEN** it exits 1, the snapshot keeps `status` `in_progress` with the new generation, and `status` reports `lifecycle_state: Reconciling`

### Requirement: Apply State Persistence Opt-Out
`apply --force-no-state` SHALL run reconciliation without writing the status snapshot or `deterministic-state.json`. The repository and ref SHALL still be read from the initialized snapshot, so it fails when not initialized, corrupt, or Detached. The flag SHALL conflict with `--state-file`. `agent` SHALL have no opt-out.

#### Scenario: Opt-out leaves the snapshot untouched
- **WHEN** `core-ops apply --force-no-state` succeeds on an initialized host
- **THEN** the status snapshot is byte-identical before and after the run

#### Scenario: Conflicting flags
- **WHEN** `core-ops apply --force-no-state --state-file x` is invoked
- **THEN** argument parsing fails with exit code 2 before any reconciliation

### Requirement: Plan Is Read-Only for Controller State
`plan` SHALL NOT create, modify, or delete the status snapshot or `deterministic-state.json`.

#### Scenario: Plan leaves state untouched
- **WHEN** `core-ops plan --host h1` runs on an initialized host
- **THEN** the status snapshot and `deterministic-state.json` are byte-identical before and after the run

### Requirement: Desired State Loaded From Source Repository
Init'd `plan`, `apply`, `agent`, and `explain` SHALL load desired state from a fresh temporary clone of the persisted `desired_state.repository` at `desired_state.requested_ref`. The status snapshot SHALL supply only the repository, the ref, and baseline provenance, never desired workloads. No persistent repository cache SHALL be kept.

#### Scenario: Snapshot does not supply workloads
- **WHEN** an init'd `plan` runs
- **THEN** the desired units come from the source repository, and the status snapshot contributes only repository, ref, and baseline revision

### Requirement: Init Command
`core-ops init <repository> <ref>` SHALL accept a local path or Git URL and a branch or tag name. On success it SHALL write a snapshot with those values in `desired_state.repository` and `desired_state.requested_ref`, `reconciliation.status` `never_run`, and `detached` `false`, print `initialized` on stdout, and exit 0. Missing parent directories SHALL be created.

#### Scenario: Fresh host
- **WHEN** `core-ops init /srv/repo main` runs with no status snapshot present
- **THEN** a `never_run` snapshot for `/srv/repo` and `main` is written and `status` reports `lifecycle_state: Initialized`

#### Scenario: Recovery after state loss
- **WHEN** the status snapshot has been deleted and the operator runs `core-ops init <repository> <ref>`
- **THEN** the controller is initialized again, and the next `apply` loads desired state from the repository

### Requirement: Init Ref Validation
`init` SHALL validate the pair by running `git ls-remote --exit-code <repository> <ref>`, and SHALL accept it only when at least one advertised ref matches. Otherwise it SHALL fail with a validation error, exit 1, naming the repository and ref and advising a branch or tag name rather than a commit SHA. No snapshot SHALL be written on failure.

#### Scenario: Commit hash rejected
- **WHEN** `core-ops init /srv/repo 012524a6bfa72681e8e64a4b0e4f69c901912d92` runs
- **THEN** it exits 1 with an error advising a branch or tag name, and no snapshot is written

#### Scenario: Unreachable repository
- **WHEN** `core-ops init file:///does/not/exist main` runs
- **THEN** it exits 1 with a "not reachable or ref ... was not found" error and writes no snapshot

#### Scenario: Tag accepted
- **WHEN** `core-ops init /srv/repo v1.0.0` runs and `v1.0.0` is a tag in the repository
- **THEN** initialization succeeds

### Requirement: Init Refuses Existing Configuration
`init` without `--force` SHALL fail with exit 1 and the error `already initialized (<path>); use --force to reinitialize` whenever a valid snapshot exists at the resolved path. It SHALL leave that snapshot unchanged.

#### Scenario: Second init
- **WHEN** `core-ops init /srv/repo main` runs twice without `--force`
- **THEN** the second invocation exits 1 with the already-initialized error and the snapshot is unchanged

### Requirement: Init Refuses Corrupt State Without Force
`init` without `--force` SHALL fail with exit 1 and the corrupt-state error when the status snapshot is present but corrupt. This error SHALL be distinct from the already-initialized error.

#### Scenario: Corrupt file without force
- **WHEN** the status snapshot contains invalid JSON and `core-ops init /srv/repo main` runs
- **THEN** it exits 1 with `state file at <path> is corrupt or unreadable; run 'core-ops init <repository> <ref> --force' to recover`

### Requirement: Init Force Reinitialization
`init --force` SHALL replace an existing or corrupt snapshot after ref validation. When the repository or ref differs from the persisted values, or the file was corrupt, it SHALL write a fresh `never_run` snapshot with `detached` `false`. `init` SHALL NOT modify `deterministic-state.json`.

#### Scenario: Different repository
- **WHEN** a host tracking repository `A` at `main` runs `core-ops init B main --force`
- **THEN** the snapshot tracks `B` and `main` with `status` `never_run`, generation 0, and no `last_applied_revision`

#### Scenario: Corrupt file with force
- **WHEN** the status snapshot is corrupt and `core-ops init /srv/repo main --force` runs
- **THEN** a valid `never_run` snapshot replaces it

### Requirement: Re-Attach Preserves History
When `init --force` is given the same repository and ref as the persisted snapshot, it SHALL keep the existing `desired_state` and `reconciliation` values, set `detached` to `false`, and refresh `controller`.

#### Scenario: Re-attach from Detached
- **WHEN** a Detached host whose snapshot holds repository `R` and ref `X` runs `core-ops init R X --force`
- **THEN** `detached` becomes `false`, while `generation`, `status`, and `last_applied_revision` are unchanged

### Requirement: Init'd Commands Source Configuration From State
Without `--source-repo`, `plan`, `apply`, and `explain` SHALL take the repository and ref only from the persisted `desired_state.repository` and `desired_state.requested_ref`. These commands SHALL NOT accept per-invocation repository or ref arguments.

#### Scenario: Plan after init
- **WHEN** `core-ops init /srv/repo main` succeeds and `core-ops plan --host h1` runs
- **THEN** the plan is computed for `/srv/repo` at `main` with no repository or ref arguments

### Requirement: Missing Initialization Error
In init'd mode, when the status snapshot is absent, `plan`, `apply`, and `explain` SHALL fail with exit 1 and `not initialized; run 'core-ops init <repository> <ref>' first (<path>)`.

#### Scenario: Plan before init
- **WHEN** `core-ops plan --host h1` runs with no status snapshot
- **THEN** it exits 1 with the not-initialized error naming the status snapshot path

### Requirement: Corrupt State Error
When the status snapshot is present but corrupt, init'd `plan`, `apply`, and `explain`, and `init` without `--force`, SHALL fail with exit 1 and `state file at <path> is corrupt or unreadable; run 'core-ops init <repository> <ref> --force' to recover`. No command SHALL treat a corrupt file as absent.

#### Scenario: Corrupt file differs from a missing file
- **WHEN** `core-ops apply` runs once with a corrupt status snapshot and once with no status snapshot
- **THEN** the first error names the file path and `--force` recovery, and the second is the not-initialized error

### Requirement: Lifecycle State Derivation
`status` SHALL report one lifecycle state. The states are `Uninitialized` (file absent), `Corrupt` (file invalid), `Detached` (`detached` true), `Reconciling` (`running` true or `status` `in_progress`), `Initialized` (`never_run`), `Converged` (`success`), and `Diverged` (`failed`). When more than one applies, they SHALL take precedence in that order.

#### Scenario: Failed attempt
- **WHEN** the snapshot has `status` `failed` and `detached` `false`
- **THEN** `status` reports `lifecycle_state: Diverged`

#### Scenario: Detached takes precedence
- **WHEN** the snapshot has `status` `success` and `detached` `true`
- **THEN** `status` reports `lifecycle_state: Detached`

### Requirement: Status Command Output
`core-ops status [--state-file <PATH>]` SHALL print `lifecycle_state: <state>`, then a `provenance` line, then the parsed snapshot re-serialized as pretty-printed JSON, and exit 0. When a parseable `deterministic-state.json` exists beside the status path, it SHALL append a `convergence scope=...` line and a `rollback target=...` line, whatever the lifecycle state. Output SHALL be identical for an unchanged snapshot.

#### Scenario: Converged host
- **WHEN** `core-ops status` runs on a host with a valid `success` snapshot
- **THEN** stdout starts with `lifecycle_state: Converged` and `provenance`, followed by the snapshot JSON including `repository`, `requested_ref`, `last_observed_revision`, and `last_applied_revision`, and the exit code is 0

#### Scenario: Retained-state summary without a snapshot
- **WHEN** the status snapshot is absent but `deterministic-state.json` exists in its directory
- **THEN** `status` prints `lifecycle_state: Uninitialized` and the absent JSON, followed by the `convergence` and `rollback` summary lines

### Requirement: Status Reports Absent and Corrupt State
`status` SHALL NOT fail when state is missing or corrupt. With no status snapshot, it SHALL print `lifecycle_state: Uninitialized` and the JSON `{"status": "absent"}`. With a corrupt file, it SHALL print `lifecycle_state: Corrupt` and JSON with `status` `corrupt`, the file `path`, and a `hint` naming `core-ops init --force <repository> <ref>`. Both cases SHALL exit 0.

#### Scenario: Corrupt file
- **WHEN** `core-ops status` runs with a truncated status snapshot
- **THEN** it prints `lifecycle_state: Corrupt` and the file path, and exits 0

### Requirement: Status Reports Detached State
When the snapshot has `detached` `true`, `status` SHALL report `lifecycle_state: Detached`. The printed snapshot SHALL include `"detached": true` and the current detached revision as `reconciliation.last_applied_revision`.

#### Scenario: After rollback
- **WHEN** `core-ops status` runs after a successful rollback to revision `R1`
- **THEN** it prints `lifecycle_state: Detached`, and the snapshot shows `"detached": true` and `last_applied_revision` `R1`

### Requirement: Rollback Enters Detached State
After a successful, executed `apply --rollback-to <revision>` (not `--rollback-plan-only`), the controller SHALL set `detached` to `true` in the status snapshot, also when it was already Detached. The attempt records the target revision as `last_observed_revision`, `last_attempted_revision`, `last_applied_revision` and `desired_state.requested_ref`. If the flag cannot be persisted, the command SHALL fail with `rollback succeeded but ...; re-run rollback to recover`.

#### Scenario: Rollback from Converged
- **WHEN** a Converged host runs `core-ops apply --rollback-to R1` and the rollback succeeds
- **THEN** the snapshot has `detached` `true`, `last_applied_revision` `R1`, and `status` `success`

#### Scenario: Further rollback while Detached
- **WHEN** a host Detached at `R1` runs `core-ops apply --rollback-to R2` and the rollback succeeds
- **THEN** the snapshot has `detached` `true` and `last_applied_revision` `R2`

#### Scenario: Plan-only rollback
- **WHEN** `core-ops apply --rollback-to R1 --rollback-plan-only` runs
- **THEN** the status snapshot is not modified

### Requirement: Apply and Explain Refuse While Detached
When the snapshot has `detached` `true`, `apply` without `--rollback-to`, and init'd `explain`, SHALL fail with exit 1 and `controller is in Detached state; run 'core-ops init --force <repository> <ref>' to reinitialize (<path>)` without reconciling.

#### Scenario: Apply while Detached
- **WHEN** `core-ops apply` runs on a Detached host
- **THEN** it exits 1 with the Detached-state error and changes no managed units

### Requirement: Plan While Detached
When the snapshot has `detached` `true`, init'd `plan` SHALL compute the plan for the persisted repository and `requested_ref`, using `last_applied_revision` as the baseline. Human output SHALL start with `[DETACHED] plan computed against detached revision <revision>; this represents what re-attaching to <requested_ref> would apply`. JSON output SHALL carry no Detached marker.

#### Scenario: Human plan while Detached
- **WHEN** `core-ops plan --host h1` runs on a Detached host
- **THEN** the first output line is the `[DETACHED]` header naming the detached revision, and nothing is reconciled

### Requirement: Backward-Compatible Snapshot Reading
A schema-1 snapshot without a `detached` field SHALL be read as not detached. A schema-1 snapshot without `desired_state.layout-version` SHALL be accepted. In both cases the existing `desired_state` values SHALL stay authoritative without re-initialization.

#### Scenario: Pre-Detached snapshot
- **WHEN** a valid schema-1 snapshot has no `detached` field
- **THEN** the controller reads it as `detached` `false` and uses its `repository` and `requested_ref`

### Requirement: Stateless Mode Bypasses Controller State
`plan`, `apply`, and `explain` with `--source-repo <PATH>` SHALL require `--host`. They SHALL NOT read or write the status snapshot, and SHALL succeed even when it is absent, corrupt, or Detached. Stateless `plan` and `explain` SHALL read no persisted controller state. `init`, `agent`, and `status` SHALL reject `--source-repo`.

#### Scenario: Stateless apply preserves init'd state
- **WHEN** `core-ops apply --source-repo ./repo --host h1` succeeds on an initialized host
- **THEN** the status snapshot is byte-identical before and after the run

#### Scenario: Stateless plan with a corrupt snapshot
- **WHEN** the status snapshot is corrupt and `core-ops plan --source-repo ./repo --host h1` runs
- **THEN** the plan succeeds and the output has no `[DETACHED]` header

#### Scenario: Missing host
- **WHEN** `core-ops plan --source-repo ./repo` runs without `--host`
- **THEN** argument parsing fails with an error naming `--host`

#### Scenario: Stateless plan on a never-initialized host
- **WHEN** `core-ops plan --source-repo ./repo --host h1` runs on a host where `core-ops init` was never run
- **THEN** the plan succeeds and no "not initialized" error is reported

#### Scenario: Stateless explain against a published example
- **WHEN** `core-ops explain --source-repo examples/01-caddy-whoami --host example container/caddy.container` runs without prior `core-ops init`
- **THEN** it exits 0 and its output is identical whether or not an unrelated init'd status snapshot exists

### Requirement: Stateless Apply Reads Retained Snapshots
Stateless `apply` SHALL write no `deterministic-state.json`. When that file is present beside the state path resolved from `CORE_OPS_STATE_FILE` or the default, stateless `apply` SHALL read it and use the latest retained snapshot for the host scope as its baseline, and SHALL fail with exit 1 when it cannot be parsed. Stateless `apply` SHALL accept `--state-file` and ignore it.

#### Scenario: Ignored state-file option
- **WHEN** `core-ops apply --source-repo ./repo --host h1 --state-file /tmp/x/status.json` succeeds
- **THEN** nothing is created under `/tmp/x`

#### Scenario: Unparseable retained-snapshot file
- **WHEN** `deterministic-state.json` beside the resolved state path holds invalid JSON and `core-ops apply --source-repo ./repo --host h1` runs
- **THEN** it exits 1 without reconciling

### Requirement: Stateless Mode Without Git
Stateless `plan` and `apply` SHALL work end to end against a directory that is not a Git working tree and holds a valid source-repository layout. No Git repository, remote, or commit SHALL be required.

#### Scenario: Non-Git apply
- **WHEN** `core-ops apply --source-repo ./repo --host h1` runs against a plain directory with a valid layout
- **THEN** the apply converges the host and reports the requested ref `(stateless)`

### Requirement: Source Repository Flag Help Text
The `--help` output of `plan`, `apply`, and `explain` SHALL document `--source-repo <PATH>`, state that it bypasses the persisted configuration written by `core-ops init`, state that it requires `--host`, and point to running `core-ops init <repo> <ref>` once for long-lived tracking.

#### Scenario: Plan help
- **WHEN** `core-ops plan --help` runs
- **THEN** the output mentions `--source-repo`, `--host`, and `core-ops init`

### Requirement: Stateless Path-Based Provenance
In stateless mode, the requested repository SHALL be the canonical absolute path of `<PATH>`. The requested ref SHALL be the full 40-character HEAD hash for a clean Git working tree, `(stateless+dirty)` for a dirty one, and `(stateless)` for a non-Git directory. If the Git probe fails, it SHALL be `(stateless)` and a warning SHALL be printed on stderr.

#### Scenario: Dirty working tree
- **WHEN** `core-ops plan --source-repo ./repo --host h1 --json` runs on a Git checkout with uncommitted changes
- **THEN** the plan's requested ref is `(stateless+dirty)`

#### Scenario: Non-Git directory
- **WHEN** `<PATH>` is not inside a Git working tree
- **THEN** the requested ref is `(stateless)` and no warning is printed

### Requirement: Stateless Source Path Errors
In stateless mode, a missing or non-directory `<PATH>` SHALL fail with exit code 64. A path whose metadata cannot be read, or that cannot be canonicalized, SHALL fail with exit code 66.

#### Scenario: Missing path
- **WHEN** `core-ops plan --source-repo ./missing --host h1` runs
- **THEN** it exits 64 with `--source-repo path does not exist: ./missing`
