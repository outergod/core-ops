# reconciliation Specification

## Purpose

Reconciliation decides and runs the host changes that bring observed state to the desired state: it diffs and orders actions, decides restarts, retries within a fixed budget, records convergence, serializes agent runs and rolls back to retained revisions.

## Requirements

### Requirement: Desired versus observed diff
The executable plan SHALL compare desired workloads with observed workloads by unit file name (config files by absolute path). A name present only in desired SHALL be an add, a name present only in observed SHALL be a remove, and a name present in both SHALL be a change when any field differs. Identical workloads SHALL produce no actions.

#### Scenario: Unchanged host yields an empty plan
- **WHEN** every desired workload is byte-identical to the observed workload of the same name
- **THEN** the executable plan contains no actions

#### Scenario: Observed-only workload is removed
- **WHEN** a managed workload is observed on the host but is absent from desired state
- **THEN** the plan contains remove actions for it

### Requirement: Action ordering by artifact kind
The executable plan SHALL sort diffs by (kind rank, unit name). Add and change ranks are: config file, mount, automount, volume, network, target, path, container, native service, socket drop-in, socket, timer, pod. Remove ranks are: timer, socket drop-in, socket, path, native service, container, target, network, volume, automount, mount, config file, pod. Each diff's actions SHALL stay contiguous in that order. Config-driven restarts and runtime recovery starts SHALL follow all diff actions.

#### Scenario: Kinds are ordered for creation
- **WHEN** a socket, a container, a network and a volume are all new
- **THEN** the volume actions come first, then the network, then the container, then the socket

#### Scenario: Same-kind diffs are ordered by name
- **WHEN** two new containers `beta.container` and `alpha.container` are planned
- **THEN** all actions for `alpha.container` come before those for `beta.container`

#### Scenario: Native service before its timer
- **WHEN** a native `cleanup.service` and `cleanup.timer` are both new
- **THEN** the actions for `cleanup.service` come before those for `cleanup.timer`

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

### Requirement: Plan has no side effects
`core-ops plan` SHALL compute and render the plan without writing, removing or reloading unit files and without starting, stopping or restarting units.

#### Scenario: Plan against an empty host
- **WHEN** `core-ops plan` runs against a host with an empty Quadlet directory and a non-empty desired state
- **THEN** the plan lists actions and the Quadlet directory is still empty afterwards

### Requirement: Config change restarts active consumers
When a managed config file is added, changed or removed, the executable plan SHALL restart every desired workload that references the file and whose runtime unit is currently active, except on-demand units. A workload references a file through `EnvironmentFile=` naming its path, or through `Volume=` whose source is that path or one of its parent directories. Restarts target the runtime unit name and run after the config file is written.

#### Scenario: Changed env file restarts running container
- **WHEN** `/etc/runner/env` changes and the active `app.container` declares `EnvironmentFile=/etc/runner/env`
- **THEN** the plan contains a restart of `app.service` after the write of `/etc/runner/env`

#### Scenario: Removed config file mounted as a volume
- **WHEN** `/etc/app/config` is removed from desired state and the active `app.container` declares `Volume=/etc/app/config:/cfg:Z`
- **THEN** the plan contains a restart of `app.service`

#### Scenario: New config file for a running container
- **WHEN** `/etc/runner/env` is added and the consuming `app.service` is already active
- **THEN** the plan contains a restart of `app.service`

### Requirement: Config change skips inactive consumers
A config file add, change or remove SHALL NOT restart a consumer whose runtime unit is inactive or not observed. A config file that no desired workload references SHALL add no restart.

#### Scenario: Stopped consumer stays stopped
- **WHEN** `/etc/runner/env` changes and `app.service` is observed inactive
- **THEN** the plan contains no restart of `app.service`

#### Scenario: New container with new config
- **WHEN** both `/etc/runner/env` and its consumer `app.container` are new
- **THEN** the plan contains no restart of `app.service`; the container is started by its own add actions

#### Scenario: Config without consumers
- **WHEN** a managed config file changes and no desired workload references it
- **THEN** the plan contains no restart actions

### Requirement: Config restart deduplication
Each consuming workload SHALL get at most one config-driven restart per plan, even when several of its config files change. A config-driven restart SHALL be omitted when the plan already restarts that workload, or starts it again after stopping it for a socket start or restart (quadlet-artifacts Socket start and restart sequence), whether the existing action names the quadlet file or the runtime unit.

#### Scenario: Container and its config both change
- **WHEN** `app.container` changes and its `/etc/runner/env` also changes while `app.service` is active
- **THEN** the plan contains exactly one restart for `app`

#### Scenario: Socket-activated container and its config both change
- **WHEN** `app.socket` and `app.container` are desired, `app.container` changes and its config file also changes
- **THEN** the plan contains exactly one restart for `app`

#### Scenario: Socket and consumed config change while the service runs
- **WHEN** `app.socket` changes, `app.container` is unchanged and references the changed `/etc/runner/env`, and `app.service` is active
- **THEN** the plan stops `app.service`, restarts `app.socket` and starts `app.service`, and contains no config-driven restart of `app.service`

### Requirement: Normalized snapshots
For deterministic planning, desired, last-applied and observed state SHALL each be represented as a snapshot of managed objects keyed by unit file name or config path and sorted by key. Each object SHALL carry its kind, its dependency references and the material fields name, unit name, artifact type, contents, enabled state and restart policy. Objects SHALL be compared by exact equality, so any byte difference in contents is a change.

#### Scenario: Matching contents compare equal
- **WHEN** the observed file contents match the desired contents byte for byte
- **THEN** the observed snapshot object equals the desired snapshot object

#### Scenario: Formatting difference is a change
- **WHEN** observed contents differ from desired contents only in whitespace
- **THEN** the object is classified update

### Requirement: Last-applied baseline
The baseline for deterministic planning SHALL be the most recent retained snapshot for the current scope in `deterministic-state.json`, next to the status snapshot. Without one, planning SHALL proceed without a baseline, and the baseline revision SHALL fall back to the last applied revision in the status snapshot. `plan --source-repo` SHALL use no baseline. An unreadable status snapshot or an unreadable or unparsable `deterministic-state.json` SHALL fail planning.

#### Scenario: Retained snapshot drives expected deletions
- **WHEN** a retained snapshot for the scope still lists an object that the desired state no longer contains and the host still has it unchanged
- **THEN** the plan uses that snapshot's revision as the baseline, classifies the object delete and records its drift as expected_change rather than stale_residue

#### Scenario: Corrupt deterministic state
- **WHEN** `deterministic-state.json` next to the status snapshot is not valid JSON
- **THEN** `core-ops plan` fails with a message containing `failed to read deterministic state` and the path

#### Scenario: Unreadable status snapshot
- **WHEN** the status snapshot path cannot be read as a file
- **THEN** `core-ops plan` fails with a message containing `failed to read persisted state` and the path

### Requirement: Deterministic action classification
Each desired object SHALL be classified: blocked when one of its dependencies is not in the desired snapshot; create when it is absent from observed state; update when the observed object differs; recover when they are equal but runtime verification failed; otherwise no_op. Classification SHALL depend only on desired versus observed state. The baseline SHALL affect drift records, reasons and semantic diffs, never the class.

#### Scenario: Mixed classifications
- **WHEN** one object differs on the host, one is missing, one depends on an undeclared object and one is observed but not desired
- **THEN** they are classified update, create, blocked and delete respectively

#### Scenario: Runtime-only failure
- **WHEN** an object's files match desired state but its unit failed runtime verification
- **THEN** the object is classified recover and the reason starts with `runtime reconciliation required:`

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

### Requirement: Stale object deletion
Observed objects absent from the desired snapshot SHALL be classified delete with reason `actual object is outside desired snapshot`. They SHALL be listed after all desired objects, in reverse dependency order of the observed graph, so dependents are deleted before their prerequisites.

#### Scenario: Consumer deleted before its config
- **WHEN** the desired snapshot is empty and the observed snapshot has `alpha.service`, which depends on `/etc/alpha/env`
- **THEN** the delete order is `alpha.service`, then `/etc/alpha/env`

### Requirement: Dependency graph from unit directives
Dependency edges SHALL come from workload contents and declared mount dependencies, resolved against desired state. Recognized directives: `EnvironmentFile=` naming a managed config path; `Volume=` whose source names a desired workload, or is a managed config path or a parent directory of one; and `Network=`, `Sockets=`, `After=`, `Requires=` and `Wants=` naming desired workloads. Edges SHALL point from prerequisite to dependent with kind explicit and reason `declared dependency`.

#### Scenario: Config and unit references become dependencies
- **WHEN** a container declares `EnvironmentFile=` for a managed config path and `Requires=` on another desired unit
- **THEN** its dependency references contain both the config path and that unit

### Requirement: Deterministic dependency ordering
Desired objects SHALL be ordered topologically with prerequisites first, and ties SHALL be broken by lexical object id. Repeated planning over identical desired, baseline and observed inputs SHALL therefore produce identical action order, classifications and output.

#### Scenario: Prerequisite precedes dependent
- **WHEN** `alpha.service` depends on `/etc/alpha/env`
- **THEN** the config object appears before `alpha.service` in the plan

#### Scenario: Repeat planning is stable
- **WHEN** the same desired, baseline and observed snapshots are planned twice
- **THEN** both plans have the same ordered actions and classifications

### Requirement: Dependency cycle rejection
A cycle in the desired or the observed dependency graph SHALL fail planning with a validation error `semantic dependency cycle detected` before any side effect. No cycle reduction rule exists.

#### Scenario: Mutual dependency
- **WHEN** `alpha.service` depends on `beta.service` and `beta.service` depends on `alpha.service`
- **THEN** planning fails with a validation error containing `semantic dependency cycle` and nothing is applied

### Requirement: Three-way drift categories
Drift records SHALL use comparison basis `three_way`. The category is external_drift when desired equals the baseline but the observed object exists and differs. It is expected_change when desired differs from the baseline, when there is no baseline and the object is missing or different on the host, or when an object no longer desired is observed exactly as in the baseline. It is stale_residue when an object no longer desired is observed and differs from the baseline or has none.

#### Scenario: Out-of-band edit
- **WHEN** desired and baseline agree on an object but the host copy was edited
- **THEN** a drift record with category external_drift is produced for it

#### Scenario: Converged object without baseline
- **WHEN** there is no baseline and the observed object equals the desired object
- **THEN** no drift record is produced for it

#### Scenario: Unknown leftover
- **WHEN** an object is observed that is neither desired nor in the baseline
- **THEN** a drift record with category stale_residue is produced for it

#### Scenario: Out-of-band deletion
- **WHEN** desired and baseline agree on an object but it is missing from the host
- **THEN** the object is classified create and no drift record is produced for it

### Requirement: Drift action and attention flags
Each drift record SHALL state whether core-ops acts automatically and whether operator attention is required. Every three-way record SHALL set automatic action; external_drift and stale_residue SHALL require attention and expected_change SHALL NOT. Each recover action without another drift record SHALL add a runtime_variance record with basis `runtime_verification`, automatic action, and attention required. Records SHALL be sorted by object id.

#### Scenario: Runtime failure surfaces as runtime variance
- **WHEN** an object is classified recover and has no other drift record
- **THEN** a runtime_variance record with basis `runtime_verification` is produced for it, with automatic action and attention required set

### Requirement: Semantic diff computation
For each desired object, the planner SHALL compute a semantic diff over the material fields of the normalized snapshots. It SHALL be empty when the observed object equals the desired object, even if the baseline differs. Otherwise it SHALL list each desired material field whose observed or baseline value differs, with the desired, observed and baseline values; a missing value reads `<absent>`. Delete actions SHALL carry no semantic diff.

#### Scenario: Historical change already applied
- **WHEN** the baseline holds older contents but the observed object equals the desired object
- **THEN** the object has an empty semantic diff

#### Scenario: Out-of-band content edit
- **WHEN** the observed contents differ from the desired contents and the baseline equals the desired object
- **THEN** the semantic diff lists only `contents`, with its desired, observed and baseline values

### Requirement: Pre-flight target validation
Before any mutation, apply SHALL resolve the target of every start, restart and stop action to a systemd unit. An unresolvable target SHALL abort the apply with `missing workload: <target>` before any file is written, leaving the host unchanged.

#### Scenario: Unknown unit target
- **WHEN** a plan contains a start action for a target that matches no desired workload, no known unit suffix and no file in the Quadlet directory
- **THEN** apply fails with `missing workload: <target>` before writing any file

#### Scenario: Unresolvable start target
- **WHEN** a plan writes `alpha.container` and starts `missing.network`, which is neither desired nor present
- **THEN** apply fails with `missing workload: missing.network` and `alpha.container` is not written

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

### Requirement: Fail-fast execution
The first action that fails SHALL abort the apply with an error, and later actions SHALL NOT run. A failed systemctl call SHALL be reported as `systemd command failed: <stderr>`. A stop SHALL count as successful when systemctl reports that the unit is not loaded or not found.

#### Scenario: Restart fails
- **WHEN** `systemctl restart` exits non-zero for one unit
- **THEN** apply stops with `systemd command failed:` followed by the stderr, and the remaining start and restart actions are not run

#### Scenario: Stopping a unit systemd no longer knows
- **WHEN** apply stops `legacy.service` and `systemctl stop` reports it is not loaded
- **THEN** the stop action succeeds and apply continues

### Requirement: Daemon reload control
Each reload action SHALL run `systemctl daemon-reload`, and a failing reload SHALL fail apply. With `--no-reload`, `core-ops apply` and `core-ops agent` SHALL complete reload actions without calling systemctl while still executing the remaining actions.

#### Scenario: Reload executed
- **WHEN** a plan that writes `alpha.container` is applied without `--no-reload`
- **THEN** `systemctl daemon-reload` runs before `alpha.service` is started

#### Scenario: Reload skipped
- **WHEN** `core-ops apply --no-reload` applies a plan that writes and starts `alpha.container`
- **THEN** no `systemctl daemon-reload` runs and `alpha.service` is still started

### Requirement: Supported mutation actions
A plan SHALL consist only of these host mutations: create a mountpoint directory, write a managed file, delete a managed file, `systemctl daemon-reload`, `systemctl start`, `restart` or `stop`, and `systemctl reenable` or `disable` of a native unit (unit-activation/Native unit enable and disable lifecycle). A computed plan containing any other step SHALL fail planning with a validation error `unsupported mutation action: <step>` before anything is applied.

#### Scenario: Unknown action rejected
- **WHEN** a computed plan contains a step outside the supported set
- **THEN** planning fails with a validation error naming the unsupported step and nothing is applied

#### Scenario: Enable step accepted
- **WHEN** a computed plan contains `systemctl reenable site-fetch.timer`
- **THEN** planning succeeds

### Requirement: Managed ownership scope
Observed state SHALL contain only managed artifacts: the unit files each artifact kind owns, as defined by quadlet-artifacts and mount-management, and the files under managed config roots. Only observed artifacts SHALL be planned for removal; a plan SHALL never stop, rewrite or remove any other host file, except a file adopted or removed as a leftover of an earlier release (quadlet-artifacts/Adoption of top-level files, Leftovers of earlier releases).

#### Scenario: Foreign host file
- **WHEN** a host file is neither an owned unit file of any artifact kind nor under a managed config root, and is neither adopted nor a recorded leftover
- **THEN** it is not observed and no plan action targets it

### Requirement: Managed config root derivation
Each managed config root SHALL be `/etc/<first path segment>` of a config destination in the evaluated desired state of the selected services, including host config overlays. Roots SHALL NOT be inferred from service names. Files outside every root SHALL never be observed or removed. When no desired destination remains under a root, it SHALL no longer be managed and files left in it SHALL be untouched.

#### Scenario: Root follows the destination, not the service name
- **WHEN** service `proxy` declares the config destination `/etc/traefik/dynamic/routes.yml`
- **THEN** the managed config root is `/etc/traefik` and `/etc/proxy` is not managed

#### Scenario: File outside every root
- **WHEN** a file exists at a path outside every managed config root
- **THEN** no plan action targets it

#### Scenario: Root dropped from desired state
- **WHEN** no selected service declares a config destination under `/etc/oldsvc` any more and `/etc/oldsvc/app.conf` still exists
- **THEN** the plan contains no action for `/etc/oldsvc/app.conf` and the file stays on disk

### Requirement: Closed-world config roots
Every regular file below a managed config root, at any depth and including dotfiles, SHALL be observed as a managed config file whose object id is its absolute path. A file that is not a desired config destination SHALL be planned for removal and classified delete. Removal SHALL delete only that file, with no systemd reload or unit stop, and SHALL leave directories in place. A file under a root that is not valid UTF-8 text SHALL fail planning with `observed state io error`.

#### Scenario: Stale file in a nested directory
- **WHEN** `/etc/traefik/traefik.yml` is desired and unchanged, and `/etc/traefik/dynamic/old.yml` exists but is not desired
- **THEN** the plan removes `/etc/traefik/dynamic/old.yml`, classifies object `/etc/traefik/dynamic/old.yml` delete and has no action for `/etc/traefik/traefik.yml`

#### Scenario: Binary file under a root
- **WHEN** a managed config root contains a file that is not valid UTF-8
- **THEN** `core-ops plan` fails with a message containing `observed state io error`

### Requirement: Config deletions are explicit
Every managed config file that apply removes SHALL appear in the plan as a delete entry whose object id is the file's absolute path, and the apply output SHALL report that entry. Apply SHALL remove a config file only for a remove action naming its absolute path under `/etc/`. If the file is already gone when the removal runs, apply SHALL fail with `missing workload: <path>`.

#### Scenario: Stale config is shown before removal
- **WHEN** `/etc/app/stale.conf` lies under a managed config root and is not desired
- **THEN** `core-ops plan` lists a delete entry for `/etc/app/stale.conf`, and `core-ops apply` removes the file and reports the entry as deleted

### Requirement: Post-apply verification
After execution, apply SHALL re-read observed state and verify every desired workload except config files, socket drop-ins and templates through its runtime unit. An active unit SHALL pass. A missing or inactive unit SHALL fail with a detail such as `unit not found` or `unit not active: <state>`. Kind-specific acceptance rules, and unit-activation/On-demand unit health for on-demand units, SHALL be applied on top of this check.

#### Scenario: Unit stays inactive
- **WHEN** `alpha.service` is still inactive after execution
- **THEN** verification records a failure for it with detail `unit not active: Inactive`

#### Scenario: Template without running instances
- **WHEN** `site-build@.container` is desired and none of its instances runs after execution
- **THEN** verification records no failure for it and the template does not prevent convergence

### Requirement: Bounded apply retry
`core-ops apply` and `core-ops agent` SHALL make at most 3 reconcile attempts per run, and each attempt SHALL re-plan, re-apply and re-verify. They SHALL stop early when the attempt converges or when blocked, repeated_failure or oscillation is detected. An error while executing actions SHALL end the run immediately without retry.

#### Scenario: Persistent failure exhausts the budget
- **WHEN** a unit stays inactive on every attempt
- **THEN** apply stops after 3 attempts with status repeated_failure, attempt count 3 and a failed run

### Requirement: Repeated failure detection
The failure signature of an attempt SHALL be the sorted list of failing targets and their details. When the latest signature has occurred in at least as many consecutive attempts as the retry budget allows, the convergence status SHALL be repeated_failure.

#### Scenario: Same failure three times
- **WHEN** three consecutive attempts fail with the same signature and the budget is 3
- **THEN** the convergence status is repeated_failure

### Requirement: Oscillation detection
When the last four attempt signatures alternate A, B, A, B with A different from B, the convergence status SHALL be oscillation.

#### Scenario: Alternating failure details
- **WHEN** four consecutive attempts fail for `alpha.service` with details alternating between two values
- **THEN** the convergence status is oscillation

### Requirement: Blocked convergence
When the latest failure signature contains a detail starting with `blocked:`, the convergence status SHALL be blocked and retry SHALL stop.

#### Scenario: Blocked prerequisite
- **WHEN** verification reports `blocked: unit not active` for a mount on the first attempt
- **THEN** the run stops after that attempt with status blocked

### Requirement: Convergence record
Each apply run that finishes its attempts without an error SHALL produce a convergence record: desired revision, scope, status (success, failed, blocked, repeated_failure or oscillation), attempt count, affected objects (the failing targets), targets that passed and failed verification, and `can_continue`, which SHALL be false for blocked, repeated_failure and oscillation. Init'd runs SHALL persist it as `latest_convergence` in `deterministic-state.json`.

#### Scenario: Repeated failure cannot continue
- **WHEN** an apply run ends with status repeated_failure
- **THEN** the persisted convergence record has `can_continue` false and lists the failing target under failed targets

### Requirement: Success boundary
An apply run SHALL succeed only when every verified workload passes after the final attempt, and SHALL fail otherwise. Only a successful init'd run SHALL retain the applied desired snapshot as rollback history. A failed run SHALL record its convergence record without retaining a snapshot.

#### Scenario: Failed run does not become rollback history
- **WHEN** an init'd apply ends with a failed verification
- **THEN** `deterministic-state.json` gets the new convergence record but no retained snapshot for that revision

### Requirement: Idempotent re-apply
After a converged apply, planning against the unchanged host SHALL produce no executable actions, and applying again SHALL report converged.

#### Scenario: Second apply is a no-op
- **WHEN** apply converges and is immediately run again with the same revision
- **THEN** the second run reports converged and writes no files

### Requirement: Convergence after a failed run
Each run SHALL plan from the desired state against freshly observed host state and SHALL NOT depend on how far an earlier run got. After a run that failed partway, the next run SHALL plan writes for desired files that are still missing or different, removals for stale managed files that are still present, and no file action for work already done.

#### Scenario: Interrupted apply resumes
- **WHEN** an earlier apply wrote a desired config file but failed before removing a stale file under the same root
- **THEN** the next plan contains a remove action for the stale file and no write for the file already written

#### Scenario: Residue from a failed first apply
- **WHEN** a quadlet file left by a failed first apply is on disk with outdated contents
- **THEN** the next plan updates that file to the desired contents

### Requirement: Managed scope identity
The reconciliation scope SHALL be `host:<name>`, where name is the non-empty `CORE_OPS_HOST` value (which `--host` sets), else the system hostname. When neither is available, the scope SHALL be `scope:default`. Retained snapshots and convergence records SHALL be keyed by this scope.

#### Scenario: Host override sets the scope
- **WHEN** `core-ops plan --host example-host` runs on a machine whose hostname is `alpha`
- **THEN** the plan scope is `host:example-host`

### Requirement: Agent run lock
After its status snapshot checks and before reconciling, `core-ops agent` SHALL create its lock file exclusively, creating missing parent directories, and write `pid=<pid>` into it. The path is `--lock-path`, else `CORE_OPS_LOCK_PATH`, else `/run/core-ops/agent.lock`. An existing file SHALL fail the run with exit 1 and `run lock already held`, whether or not its owner still runs. Other creation failures SHALL exit 1 with `run lock io error`. `core-ops apply` SHALL NOT take this lock.

#### Scenario: Overlapping run
- **WHEN** one agent run holds `/run/core-ops/agent.lock` and a second `core-ops agent` starts
- **THEN** the second run exits 1 with `run lock already held` and changes nothing

#### Scenario: Stale lock file
- **WHEN** a previous agent process was killed and left its lock file behind
- **THEN** subsequent agent runs fail with `run lock already held` until the file is removed or the host reboots and `/run` is cleared

#### Scenario: Lock directory not writable
- **WHEN** the agent runs with `--lock-path` inside a directory it cannot create files in
- **THEN** the process exits 1 with a diagnostic containing `run lock io error` and nothing is reconciled

### Requirement: Agent run lock release
`core-ops agent` SHALL remove its lock file when the reconciliation run returns, whether the run succeeded, finished with a failed outcome or aborted with an error. If removing the lock file fails after a run that produced an outcome, the agent SHALL fail with exit status 1 and a `run lock io error` diagnostic, and SHALL emit no audit event for that run.

#### Scenario: Release after failure
- **WHEN** an agent run aborts because the source repository cannot be loaded
- **THEN** the lock file no longer exists after the process exits and the next run can acquire it

### Requirement: Rollback retention window
After each successful init'd apply, the desired snapshot SHALL be retained in `deterministic-state.json`, keyed by revision and scope, replacing an earlier entry for the same pair. When more than 10 snapshots are retained, the oldest SHALL be marked as no longer retained but kept in the file.

#### Scenario: Window overflow expires the oldest
- **WHEN** the history window is 2 and revisions rev-1, rev-2 and rev-3 are retained in order
- **THEN** only rev-2 and rev-3 remain retained and rev-1 is kept but marked not retained

### Requirement: Rollback eligibility
`core-ops apply --rollback-to <rev>` SHALL be rejected before any host or state change unless a snapshot for `<rev>` exists (else missing_snapshot), was recorded on the current scope (else incompatible_scope), and is still retained (else expired). The validation error SHALL read `rollback target <rev> is <eligibility>: <reason>`, with `<eligibility>` one of `MissingSnapshot`, `IncompatibleScope` or `Expired`.

#### Scenario: Expired target
- **WHEN** the snapshot for rev-1 exists but is no longer retained
- **THEN** rollback fails with a message containing `Expired` and `retained snapshot expired from rollback window`

#### Scenario: Unknown target
- **WHEN** no snapshot exists for the requested revision
- **THEN** rollback fails with a message containing `MissingSnapshot`

#### Scenario: Snapshot from another host
- **WHEN** the snapshot for rev-1 was recorded on scope `host:beta` and the current scope is `host:alpha`
- **THEN** rollback fails with a message containing `IncompatibleScope`

### Requirement: Revision-anchored reconciliation history
In init'd mode the desired revision SHALL be the full commit hash that Git resolves after checking out the requested ref. Plan revisions, retained snapshots and convergence records SHALL carry this hash, never the requested ref. A rollback target SHALL match a retained revision exactly, so a branch name, tag or abbreviated hash SHALL be rejected as missing_snapshot.

#### Scenario: Applied revision is the resolved commit
- **WHEN** an init'd apply with requested ref `main` succeeds
- **THEN** the retained snapshot and the convergence record carry the full commit hash that `main` pointed to

#### Scenario: Branch name as rollback target
- **WHEN** the snapshot for the commit `main` points to is retained and `core-ops apply --rollback-to main` is run
- **THEN** rollback is rejected with a message containing `MissingSnapshot`

### Requirement: Rollback target must be fetchable from Git
Rollback, including `--rollback-plan-only`, SHALL clone the init'd source repository into a temporary directory, fetch and check out `<rev>`, and load desired state from it before checking eligibility. If that fails, rollback SHALL fail with that error (for example `git fetch failed` or `git checkout failed`) and SHALL change neither the host nor the state files, even when a retained snapshot for `<rev>` is eligible.

#### Scenario: Retained revision missing from the repository
- **WHEN** rev-1 has an eligible retained snapshot but its commit is no longer in the source repository
- **THEN** rollback fails with a `git checkout failed` error and nothing is applied

### Requirement: Rollback preconditions
Rollback SHALL require init'd state and SHALL exit 1 before any side effect when combined with `--source-repo` (citing the persisted retention chain set by `core-ops init`) or with `--force-no-state` (`rollback requires a persisted state path`). A missing status snapshot SHALL fail with `not initialized`, a missing `deterministic-state.json` with `deterministic rollback state is absent`. Rollback SHALL be allowed while Detached. `--rollback-plan-only` SHALL require `--rollback-to`.

#### Scenario: Stateless rollback is refused
- **WHEN** `core-ops apply --source-repo ./repo --host h1 --rollback-to rev-1` is run
- **THEN** it exits 1 with a message that `--rollback-to` is incompatible with stateless `--source-repo`, and changes no managed units or state

#### Scenario: Opt-out rollback is refused
- **WHEN** `core-ops apply --force-no-state --rollback-to rev-1` runs on an initialized host
- **THEN** it exits 1 with `rollback requires a persisted state path` and nothing is reconciled

#### Scenario: Rollback from Detached
- **WHEN** the controller is Detached and an eligible rollback target is requested
- **THEN** the rollback proceeds

### Requirement: Rollback planning through the normal planner
Rollback SHALL be planned by the deterministic planner, with the retained target snapshot as desired state, the latest retained snapshot for the scope as baseline, and the current observed snapshot as actual state. Action reasons SHALL be prefixed with `rollback to <rev>:`. Delete and replace reasons SHALL read `rollback to <rev> requires disruptive <class>`.

#### Scenario: Rollback plan context
- **WHEN** rollback to rev-1 is planned while rev-2 is the latest retained snapshot
- **THEN** the plan's desired revision is rev-1, its baseline revision is rev-2, and its action reasons contain `rollback to rev-1`

### Requirement: Rollback plan-only mode
With `--rollback-plan-only`, core-ops SHALL compute the rollback plan, print it as a rollback preview and make no host or state changes. The run summary SHALL be `rollback plan ready for <rev>`.

#### Scenario: Preview only
- **WHEN** `core-ops apply --rollback-to <rev1> --rollback-plan-only` is run against an eligible target
- **THEN** no unit files are written and neither the status snapshot nor `deterministic-state.json` changes

### Requirement: Rollback execution
Without `--rollback-plan-only`, core-ops SHALL apply the source repository at the target revision through the normal apply path, including retry, verification and state recording. Afterwards, it SHALL record the target as `latest_rollback_target` and the run's convergence record as `latest_convergence` in `deterministic-state.json`.

#### Scenario: Executed rollback
- **WHEN** an eligible rollback to rev-1 is executed
- **THEN** the host is reconciled to rev-1 and `deterministic-state.json` names rev-1 as the latest rollback target

### Requirement: On-demand units get no restart classification
Neither dependency-driven restart rule SHALL reclassify an on-demand unit (unit-activation/On-demand unit recognition): a no_op on-demand object stays no_op when a dependency is classified create, update, replace or restart, and when its contents reference a deleted config path. This matches the executable plan, which never restarts it (unit-activation/On-demand activation guard).

#### Scenario: On-demand unit depending on a changed config
- **WHEN** a config object is classified update and the unchanged on-demand `site-fetch.container` depends on it
- **THEN** `site-fetch.container` stays classified no_op

#### Scenario: On-demand unit referencing a deleted config
- **WHEN** `/etc/site-fetch/env` is deleted and the unchanged on-demand `site-fetch.container` still declares `EnvironmentFile=/etc/site-fetch/env`
- **THEN** `site-fetch.container` stays classified no_op

### Requirement: Failed on-demand unit drift record
A failed on-demand unit (unit-activation/On-demand unit health) without another drift record SHALL add a runtime_variance drift record with basis `runtime_verification`, attention required, and no automatic action.

#### Scenario: Failed on-demand unit
- **WHEN** the on-demand `site-deploy.service` failed its last run and `site-deploy.container` has no other drift record
- **THEN** a runtime_variance record with basis `runtime_verification` is produced for it, with attention required and without automatic action
