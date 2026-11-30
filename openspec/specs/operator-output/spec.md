# operator-output Specification

## Purpose

Defines what operators and automation see from `core-ops plan`, `apply` and `explain`: the machine-readable JSON documents, the human-readable renderings derived from them, live apply progress, and error diagnostics.

## Requirements

### Requirement: Managed object identity
Every object in plan, apply and explain output SHALL carry an identity with `resource_type`, `name` and `display_id`. `display_id` SHALL be `<resource_type>/<name>` with a leading `config:` prefix or `/` removed from the name. `resource_type` SHALL be one of `container`, `volume`, `network`, `socket`, `mount`, `automount`, `service`, `config` or `resource`, derived from the object kind and its file extension.

#### Scenario: Container object
- **WHEN** a plan contains the Quadlet file `caddy.container`
- **THEN** its identity is `resource_type` `container`, `name` `caddy.container` and `display_id` `container/caddy.container`

#### Scenario: Config file object
- **WHEN** a plan contains the config file `/etc/caddy/Caddyfile`
- **THEN** its `display_id` is `config/etc/caddy/Caddyfile`

#### Scenario: Deleted object keeps its specific type
- **WHEN** `alpha.volume` is planned for deletion and is no longer in the desired dependency graph
- **THEN** its `display_id` is `volume/alpha.volume`

### Requirement: JSON output flag
`core-ops plan`, `core-ops apply` and `core-ops explain` SHALL accept `--json` and then print exactly one compact, single-line JSON document to stdout and no human-readable text. For `plan` and `apply`, argument parsing SHALL reject `--json` combined with `--verbose`.

#### Scenario: Plan JSON with an audit directory
- **WHEN** `core-ops plan --json --audit-dir D` runs
- **THEN** stdout parses as one JSON document with `view_kind` `plan` and contains no `audit` line

#### Scenario: JSON and verbose together
- **WHEN** an operator runs `core-ops apply --json --verbose`
- **THEN** the command fails with a usage error before reconciling

### Requirement: Plan JSON document
`plan --json` SHALL print an object with `view_kind` `plan`, `revision_context`, `summary` and `entries`, and no other top-level field. `entries` SHALL hold one entry per managed object in deterministic plan order, including unchanged objects and objects to delete. Each entry SHALL have `object`, `action`, `causes`, `dependencies`, `order_index` (0-based and consecutive), `unchanged` (true only for `no_op`) and, when applicable, `diff`, `instances` and `activated_service`.

#### Scenario: Update and dependent restart are separate entries
- **WHEN** a config file changes and a container that depends on it must restart
- **THEN** `entries` holds one `update` entry for the config file and one `restart` entry for the container, each with its own causes

#### Scenario: No legacy diff list
- **WHEN** `plan --json` runs
- **THEN** the document has no top-level `diffs` field

#### Scenario: Template update with a running instance
- **WHEN** `site-build@.container` changes while `site-build@main.service` runs
- **THEN** the template's entry has action `update` and an `instances` array, and no entry exists for `site-build@main.service`

### Requirement: Plan summary counts
The plan `summary` SHALL contain `changed_count` (entries whose action is not `no_op`, `blocked` or `skipped`), `unchanged_count`, `blocked_count`, `skipped_count` and `total_count` (all entries).

#### Scenario: Mixed plan
- **WHEN** a plan has one `update`, one `recover`, one `blocked` and two `no_op` entries
- **THEN** `summary` is `changed_count` 2, `unchanged_count` 2, `blocked_count` 1, `skipped_count` 0 and `total_count` 5

### Requirement: Plan action vocabulary
Plan entry `action` SHALL be one of `create`, `update`, `replace`, `delete`, `recover`, `restart`, `no_op`, `blocked` or `skipped`. The planner SHALL emit only `create`, `update`, `delete`, `recover`, `restart`, `no_op` and `blocked`; `replace` and `skipped` are reserved contract values that current plans never contain. A failed on-demand unit SHALL stay `no_op` (unit-activation/On-demand unit health).

#### Scenario: Runtime-only recovery
- **WHEN** an object's declarative state is unchanged but its runtime verification fails
- **THEN** its plan entry has action `recover`, not `no_op`

#### Scenario: Failed on-demand unit
- **WHEN** the on-demand `site-deploy.container` is unchanged and its last run failed
- **THEN** its plan entry has action `no_op` and one cause of kind `runtime_variance`

### Requirement: Cause kind vocabulary
A cause SHALL have `kind` and `summary`, and MAY have `source_object` and `details`. `kind` SHALL be one of `desired_change`, `drift`, `dependency_change`, `dependency_failure`, `blocked_prerequisite`, `runtime_variance`, `recovery_required`, `replacement_required`, `restart_required` or `no_change`. Current output never emits `dependency_failure`, `replacement_required`, `restart_required` or `no_change`.

#### Scenario: Cause serialization
- **WHEN** a cause has no source object and no details
- **THEN** its JSON contains only `kind` and `summary`

### Requirement: Plan entry causes
Each non-`no_op` entry SHALL have exactly one cause. When the planner recorded drift for the object, that cause SHALL have kind `runtime_variance` or `drift`, with `details.comparison_basis` and `details.details`, and a `no_op` entry SHALL carry it too. Otherwise the kind SHALL follow the action (`desired_change` for create, update and delete, `dependency_change` for restart, `recovery_required` for recover, `blocked_prerequisite` for blocked) and `no_op` entries SHALL have none.

#### Scenario: Externally drifted object
- **WHEN** a service differs on the host from both desired and last-applied state
- **THEN** its `update` entry has a cause of kind `drift`

#### Scenario: Unchanged object
- **WHEN** an object needs no action and desired, last-applied and host state agree
- **THEN** its entry has action `no_op` and an empty `causes` array

#### Scenario: Host already matches a new desired state
- **WHEN** a config file's desired and host contents are `demo-v2` while last-applied state recorded `demo-v1`
- **THEN** its entry has action `no_op` and one cause of kind `drift`

### Requirement: Restart cause names its trigger
A `restart` entry without recorded drift SHALL have a cause of kind `dependency_change` whose `source_object` is the first of the object's declared dependencies whose action is `create`, `update`, `replace` or `restart`. When no such prerequisite exists, as for a removed config file, `source_object` SHALL be omitted and the summary SHALL name the trigger.

#### Scenario: Config change restarts a container
- **WHEN** `config/etc/app.env` is updated and `app.container` depends on it
- **THEN** the `app.container` restart cause has kind `dependency_change` and `source_object.display_id` `config/etc/app.env`

### Requirement: Recover cause carries the runtime variance
A `recover` entry SHALL carry a cause whose summary states the failing runtime verification. Its kind SHALL be `runtime_variance` with `details.comparison_basis` `runtime_verification`, or `drift` when the planner had already recorded non-runtime drift for the object. Recover entries SHALL have no `diff`.

#### Scenario: Inactive unit
- **WHEN** `app.service` matches desired state but verification reports `unit not active: failed`
- **THEN** its `recover` entry's first cause has kind `runtime_variance` and the entry has no `diff`

### Requirement: Plan entry dependencies
Each plan entry's `dependencies` SHALL list a `prerequisite` edge for every direct prerequisite in the planner's dependency graph and a `blocker` edge for every referenced dependency that is not a direct prerequisite, such as one absent from desired state, sorted by `display_id`. Plan entries SHALL NOT list dependents. The JSON SHALL include these edges even when human output collapses them.

#### Scenario: Unchanged service with prerequisites
- **WHEN** an unchanged service depends on an unchanged config file and an unchanged network
- **THEN** its JSON entry lists two `prerequisite` edges while the default human plan prints no `requires` tree for it

#### Scenario: Missing dependency
- **WHEN** a service references `missing.mount`, which is not in desired state
- **THEN** its entry has action `blocked` and a `blocker` edge to `mount/missing.mount`

### Requirement: Plan entry diff
A plan entry SHALL include `diff` only when the planner's semantic diff for the object is non-empty. `diff.details` SHALL map each desired field whose value differs from the host or last-applied value to `desired=<value> actual=<value> applied=<value>`, with `<absent>` for a missing value. `diff.kind` SHALL be `creation` for create, `line_based` when contents differ and `semantic_only` otherwise. Delete entries SHALL carry no `diff`, so `deletion` and `replacement` are never emitted.

#### Scenario: Changed image only
- **WHEN** only a container's `image` field differs
- **THEN** `diff.kind` is `semantic_only`, `diff.summary` is `image` and `diff.details.image` holds the desired, actual and applied values

#### Scenario: Host already matches desired
- **WHEN** desired and host state match but last-applied state differs
- **THEN** the entry has no `diff`

#### Scenario: Orphaned object
- **WHEN** `whoami.container` exists on the host but not in desired state
- **THEN** its `delete` entry has no `diff`

### Requirement: Diff summary wording
`diff.summary` SHALL be `content` when file contents are the only significant difference, the field name when exactly one other significant field differs, `definition` when no significant field differs, and `<n> fields changed` otherwise. The fields `name`, `unit_name`, `quadlet_type`, `enabled_state` and `restart_policy` SHALL NOT count as significant.

#### Scenario: New file
- **WHEN** a config file is created and its contents and `enabled_state` differ
- **THEN** `diff.summary` is `content`

### Requirement: Line-based diff text
When file contents differ, `diff.unified_diff` SHALL start with the lines `--- previous` and `+++ desired`, followed by every line of the current host content prefixed `- ` and then every line of the desired content prefixed `+ `, with absent content contributing no lines. It SHALL NOT contain hunk headers or unchanged context lines.

#### Scenario: Changed environment value
- **WHEN** the host file contains `foo=1` and the desired file contains `foo=2`
- **THEN** `unified_diff` is `--- previous`, `+++ desired`, `- foo=1`, `+ foo=2`

### Requirement: Revision context fields
Plan, apply and explain JSON SHALL include `revision_context` with `target_revision`, the resolved immutable revision or `unknown`. When known it SHALL also include `requested_repository`, `requested_ref`, `scope_id`, `last_applied_revision`, `last_applied_requested_repository`, `last_applied_requested_ref` and `change_revision`, which equals the target revision. Unknown optional fields SHALL be omitted, never `null`.

#### Scenario: Retained prior selector
- **WHEN** revision `rev-1` was applied from ref `demo-uat-v1` and the plan targets `rev-2` from ref `demo-uat-v2`
- **THEN** `revision_context` has `target_revision` `rev-2`, `requested_ref` `demo-uat-v2`, `last_applied_revision` `rev-1` and `last_applied_requested_ref` `demo-uat-v1`

#### Scenario: Stateless plan
- **WHEN** `plan --source-repo` runs
- **THEN** `revision_context` has no `last_applied_*` fields

### Requirement: Revision rendering in human output
Human output SHALL render a revision as its first 8 characters, or verbatim when it starts with `(` as stateless sentinels do. It SHALL append ` (<ref>)` when the ref is meaningful: non-empty after trimming, not equal to the revision, and neither a prefix of the other. The ref is the requested ref for the target revision and the last-applied requested ref for the last-applied revision. The requested repository SHALL NOT appear in human output.

#### Scenario: Meaningful ref
- **WHEN** the target is `454ac5f18bd1…` requested as `demo-uat-v2`
- **THEN** it renders as `454ac5f1 (demo-uat-v2)`

#### Scenario: Ref equal to the commit
- **WHEN** a stateless git checkout reports the full commit hash as the requested ref
- **THEN** only the 8-character revision is rendered

### Requirement: Plan header
Human plan output SHALL contain a header line `Plan for host <host> @ <revision>` underlined with `─` of equal length, where `<host>` is the scope without its `host:` prefix. When a last-applied revision exists and differs from the target, `<revision>` SHALL be `<previous> → <target>`. When a last-applied revision exists and external drift or stale residue was detected, ` (with drift)` SHALL be appended.

#### Scenario: Revision transition
- **WHEN** the last applied revision is `221145e6…` from `demo-uat-v1` and the target is `454ac5f1…` from `demo-uat-v2` on host `alpha`
- **THEN** the header reads `Plan for host alpha @ 221145e6 (demo-uat-v1) → 454ac5f1 (demo-uat-v2)`

#### Scenario: External drift on the same revision
- **WHEN** the target equals the last applied revision `rev-2` and a service drifted on the host
- **THEN** the header reads `Plan for host alpha @ rev-2 (with drift)`

### Requirement: First-run and recovery header suffix
When no last-applied revision is known, plan and apply headers SHALL append ` (first run)` if the host has no observed managed objects and ` (recovery from failed initial apply)` if it has some. In stateless mode (`--source-repo`) the suffix SHALL be ` (first run)` on a host without observed objects and omitted otherwise.

#### Scenario: Residual units without provenance
- **WHEN** an init'd apply runs with no last-applied revision and the Quadlet directory already holds `alpha.container`
- **THEN** the header ends with `(recovery from failed initial apply)`

#### Scenario: Stateless plan on a populated host
- **WHEN** `plan --source-repo` runs on a host that already has managed objects
- **THEN** the header carries neither suffix

### Requirement: Plan grouping
Human plan output SHALL group entries under the headings `[+] Create`, `[~] Update`, `[↺] Recover`, `[↻] Restart`, `[!] Blocked`, `[-] Delete` and `[·] Unchanged`, in that order, each followed by ` • <count>`. Empty groups SHALL be omitted. Entries within a group SHALL keep plan order, and every entry, including each unchanged one, SHALL be listed with its own entry line.

#### Scenario: Changed objects before unchanged ones
- **WHEN** a plan has one update and three unchanged objects
- **THEN** the `[~] Update • 1` group precedes `[·] Unchanged • 3`, which lists each unchanged object on its own line

### Requirement: Plan entry line
Each human plan entry line SHALL show the action marker, the `display_id` and a tab-aligned label. The marker and label SHALL be `[+]` `missing` for create, `[~]` `update` for update, `[↺]` `recover` for recover, `[↻]` `dependency changed` for restart, `[!]` `blocked` for blocked, `[-]` `orphaned` for delete and `[·]` `unchanged` for no-op.

#### Scenario: Orphaned object
- **WHEN** `whoami.container` exists on the host but not in desired state
- **THEN** the Delete group shows `[-] container/whoami.container` labeled `orphaned`

### Requirement: Plan cause line
Beneath a `restart`, `recover` or `blocked` entry, human plan output SHALL print an indented cause line. It SHALL be `dependency changed: <display_id>` of the restart source object (or the cause summary when there is none), the cause summary for recover, and for blocked the cause summary unless it equals `blocked`. Create, update and delete entries SHALL have no cause line.

#### Scenario: Restart line
- **WHEN** `app.service` restarts because `app.container` restarts
- **THEN** beneath `service/app.service` the plan prints `dependency changed: container/app.container`

### Requirement: Plan dependency tree
Human plan output SHALL print `requires` and a tree under an entry when it has a non-`no_op` prerequisite or a blocker, except for recover entries; with `--verbose` it SHALL do so for every entry with dependencies. The tree SHALL list direct prerequisites sorted by `display_id` using `├─` and `└─`, each with its own marker and label, nest their prerequisites, and show blockers as `[!] … blocked` without expanding them.

#### Scenario: Restart tree
- **WHEN** `app.service` restarts because `app.container` restarts, which depends on an updated `config/etc/app.env` and an unchanged `mount/data.mount`
- **THEN** the tree shows `└─ [↻] container/app.container` with nested `├─ [~] config/etc/app.env` and `└─ [·] mount/data.mount`

#### Scenario: Verbose expands unchanged trees
- **WHEN** `plan --verbose` runs on a plan where every object is unchanged
- **THEN** unchanged entries with prerequisites show `requires` trees

### Requirement: Plan diff evidence
Human plan output SHALL print `Δ <diff summary>` and the diff body after an entry's cause line and dependency tree, so that the action label and explanation always precede diff evidence.

#### Scenario: Updated image
- **WHEN** a service's image changes
- **THEN** the entry shows its label line, then `Δ image`, then `image: previous=<host value> desired=<desired value>`

### Requirement: Human diff truncation
Without `--verbose`, plan and apply output SHALL show a line-based diff with more than 6 added and removed lines as its first 6 lines without the headers, followed by `...`, and SHALL append `(<n> additions, <m> deletions)` to the summary, naming only the non-zero side when the other is zero. Shorter diffs, and all diffs with `--verbose`, SHALL be shown in full including the `--- previous` and `+++ desired` headers.

#### Scenario: New 24-line container file
- **WHEN** a plan creates a container whose file has 24 lines
- **THEN** the entry shows `Δ content (24 additions)`, six `+ ` lines and `...`

### Requirement: Field diff rendering
For a diff without line-based text, human output SHALL list each significant differing field as `<field>: previous=<host value> desired=<desired value>`, sorted by field name, with each value flattened to one line and, when longer than 120 bytes, cut to its first 120 bytes followed by `...`.

#### Scenario: Long value
- **WHEN** a field's desired value is a 200-character ASCII string
- **THEN** the rendered line shows its first 120 characters followed by `...`

### Requirement: Plan summary line
Human plan output SHALL end with a `Summary` heading and one line of `<n> <noun>` phrases joined by ` • ` in the order create, update, recover, restart, delete, blocked, skipped, unchanged. The nouns `create`, `update`, `recover`, `restart` and `delete` SHALL take an `s` for counts other than 1. Zero counts SHALL be omitted unless `--verbose` is given.

#### Scenario: Mixed counts
- **WHEN** a plan has one recover, one blocked, one skipped and one unchanged entry
- **THEN** the summary line is `1 recover • 1 blocked • 1 skipped • 1 unchanged`

### Requirement: ANSI styling
Human-readable plan, apply and explain output SHALL style headings and action markers with ANSI SGR escape sequences whether or not stdout is a terminal. No flag or environment variable SHALL disable them.

#### Scenario: Output piped to a file
- **WHEN** `core-ops plan` output is redirected to a file
- **THEN** the file contains ANSI escape sequences, with create markers green, update yellow, delete red, restart and recover blue, blocked magenta and unchanged dim

### Requirement: Apply JSON document
`apply --json` SHALL print, once the run has finished, one object with `view_kind` `apply`, `revision_context`, `phases`, `events` and `summary`. `summary` SHALL carry the plan counts `changed_count`, `unchanged_count`, `blocked_count`, `skipped_count` and `total_count`. Nothing SHALL be printed to stdout before it.

#### Scenario: Converged apply
- **WHEN** `apply --json` completes successfully
- **THEN** stdout holds one JSON document with `view_kind` `apply`, arrays `phases` and `events`, and an object `summary`, and no `execution` or `objects` field

### Requirement: Apply phase events
Apply `phases` SHALL list, with `sequence` 0 to 11, a `started` and then a terminal event for each of `resolution`, `graph_construction`, `planning`, `execution`, `convergence_check` and `final_summary`, in that order. Every terminal state SHALL be `completed` except `convergence_check`, which SHALL be `failed` unless the run converged.

#### Scenario: Non-converging run
- **WHEN** the convergence record reports repeated failure
- **THEN** the `convergence_check` phase ends `failed` and every other phase ends `completed`

### Requirement: Apply execution events
Apply `events` SHALL follow plan order with `sequence` continuing after the phases. Each `create`, `update`, `delete`, `recover` or `restart` entry SHALL yield `object_progress` `pending`, `object_progress` `running` and one `object_terminal` event. A `no_op` or `blocked` entry SHALL yield one `object_terminal` event and a `skipped` entry one `object_skipped` event. Each event SHALL carry `object`, `action` and `phase`.

#### Scenario: Recovery action
- **WHEN** apply recovers `frontend.container` successfully
- **THEN** its events are `pending`, `running` and `recovered`, each with `action` `recover`

### Requirement: Apply terminal states
An `object_terminal` event's `state` SHALL be `created`, `updated`, `deleted`, `recovered` or `restarted` for a successful action, `unchanged` for `no_op` and always `blocked` for `blocked`. For any other entry, including `no_op`, it SHALL be `failed` when the object's name, runtime unit or `display_id` is among the convergence record's failed actions, or its post-apply runtime verification failed.

#### Scenario: Unchanged object fails verification
- **WHEN** a `no_op` object's verification reports `unit is inactive`
- **THEN** its terminal event has `state` `failed`, `phase` `convergence_check` and cause summary `unit is inactive`

#### Scenario: Failure reported by runtime unit
- **WHEN** the convergence record lists `frontend.service` as failed for the planned recovery of `frontend.container`
- **THEN** the `frontend.container` terminal event is `failed`, not `recovered`

### Requirement: Restarted state derivation
Apply output SHALL report a `restart` plan entry as `restarted` unless the convergence record lists it as failed or its post-apply verification failed, in which case it SHALL report `failed`. The state SHALL be derived from the plan entry, the convergence record and verification results, not from the unit operations apply executed.

#### Scenario: Restart succeeds
- **WHEN** a config file change plans `restart` for `app.container`, the convergence record has no failed actions and verification passes
- **THEN** the `app.container` terminal event has `state` `restarted`

#### Scenario: Restart fails
- **WHEN** a config file change plans `restart` for `app.container` and the convergence record lists `app.container` as failed
- **THEN** the `app.container` terminal event has `state` `failed`, not `restarted`

#### Scenario: Planned restart of an inactive socket-activated service
- **WHEN** the plan shows `restart` for a socket-activated service whose unit was inactive before apply, so apply issues no restart for it, and its verification passes because its sockets are listening
- **THEN** its terminal event still has `state` `restarted`

### Requirement: Apply failure event detail
A `failed` terminal event SHALL have `phase` `convergence_check` and a cause of kind `runtime_variance` with the verification details as summary when verification failed, and otherwise, for action entries, the entry's first plan cause. Failed action events and `blocked` events SHALL list the entry's dependency objects, if any, as `impacted_objects`. Successful events SHALL carry the first plan cause, and `unchanged` events SHALL have neither `cause` nor `impacted_objects`.

#### Scenario: Unchanged event fields
- **WHEN** an object is unchanged and verifies successfully
- **THEN** its terminal event JSON has no `cause` and no `impacted_objects` key

### Requirement: Apply human header
Human apply output SHALL start with `Apply for host <host> @ <revision>` underlined with `─`, followed by an `Execution` heading. For a host with a last-applied revision that differs from the target, `<revision>` SHALL be `<previous> → <target>`. Apply headers SHALL NOT carry ` (with drift)`.

#### Scenario: Managed transition
- **WHEN** apply moves host `alpha` from `221145e6…` (`demo-uat-v1`) to `454ac5f1…` (`demo-uat-v2`)
- **THEN** the header reads `Apply for host alpha @ 221145e6 (demo-uat-v1) → 454ac5f1 (demo-uat-v2)`

### Requirement: Non-interactive live apply
When stdout is not a terminal and `--json` is absent, apply SHALL stream append-only output: the header first, then per live object a progress line labeled `creating...`, `updating...`, `deleting...`, `recovering...` or `restarting...` with any dependencies listed as `- <display_id>` under `requires`, then a terminal line labeled `created`, `updated`, `deleted`, `recovered` or `restarted` when it completes, and finally the remaining blocks and the summary.

#### Scenario: First apply streamed to a pipe
- **WHEN** apply creates `alpha.container` with stdout redirected
- **THEN** the output shows `container/alpha.container` with `creating...`, later `created`, and then `Summary`, in that order

### Requirement: Interactive live apply
When stdout is a terminal and `--json` is absent, apply SHALL show the in-progress object on one line with a rotating `◰◳◲◱` spinner redrawn in place and without a `requires` block, SHALL replace that line with the object's terminal line when it finishes, and SHALL start the final block on a new line.

#### Scenario: Update in a terminal
- **WHEN** apply updates `frontend.container` in a terminal
- **THEN** the progress line shows `container/frontend.container` and `updating...` without its dependencies

### Requirement: Live apply visibility
Live apply output SHALL print progress lines only for create, update, delete, recover and restart entries. After execution it SHALL print blocks for failed and blocked objects and for actions not already printed live; with `--verbose` it SHALL also print `unchanged` and `skipped` objects. Objects already printed live as successfully completed SHALL NOT be repeated.

#### Scenario: Default apply hides unchanged objects
- **WHEN** apply creates one object and leaves four unchanged
- **THEN** the execution section shows only the created object and the summary reads `1 create • 4 unchanged`

### Requirement: Apply entry detail
Live terminal lines SHALL show only marker, `display_id` and label. Post-execution blocks and non-streamed reports SHALL print `because <first cause summary>` for a successful action or a blocked object and the failure cause for a failed one, then a `requires` tree when a prerequisite is not `no_op` or a blocker exists (not for recover entries), then diff evidence for created, updated, deleted and failed objects.

#### Scenario: Recovered object
- **WHEN** a non-streamed apply report covers the recovery of `frontend.container`, whose prerequisites are unchanged
- **THEN** its block shows `recovered`, `because runtime reconciliation required…` and no `requires` tree

### Requirement: Apply failure block
A failed object SHALL be rendered as its own block: `[!] <display_id>` labeled `failed`, a failure message, `failed during <phase>` and `suggested checks` listing `core-ops explain <display_id>`, `systemctl status <unit>`, `journalctl -u <unit> -b` and, for mounts, `findmnt <path>`. `<unit>` is the unit name derived from the object name, as in explain metadata.

#### Scenario: Unit fails verification
- **WHEN** `frontend.container` fails verification with `unit is inactive`
- **THEN** the block shows `unit is inactive`, `failed during Verifying`, `core-ops explain container/frontend.container`, `systemctl status frontend.service` and `journalctl -u frontend.service -b`

### Requirement: Execution failure aborts apply
When execution reports a failed host operation for an object, live human apply SHALL print the failure block at once with the trimmed error message, omitted when empty or only `systemd command failed`, and `failed during Applying`. Apply SHALL then stop without a `Summary`, print an `apply error:` diagnostic and exit with status 1. With `--json`, no apply document SHALL be printed.

#### Scenario: Bare systemd error
- **WHEN** a systemd command fails with the message `systemd command failed:` while apply updates `frontend.container`
- **THEN** the block omits that message, still shows `failed during Applying` and `suggested checks`, and no `Summary` follows

### Requirement: Post-run failure block
An object that failed convergence or post-apply verification SHALL be rendered after execution with the failure cause summary as its message, its `requires` tree when it has a non-`no_op` prerequisite or a blocker, its diff evidence when it has a diff, and `failed during Verifying`.

#### Scenario: Unchanged object fails verification
- **WHEN** an unchanged `frontend.container` reports `unit is inactive` after apply and convergence ends in repeated failure
- **THEN** its block shows `unit is inactive` and `failed during Verifying`, and the summary ends with `Outcome: non-converging`

### Requirement: Apply phase narration
Live human apply output SHALL NOT narrate phases, with or without `--verbose` (alias `--debug`). Only the non-streamed report printed for `apply --rollback-to <rev> --verbose` SHALL contain a `Phases` section, listing `Resolving desired state`, `Building dependency graph`, `Planning`, `Applying`, `Verifying` and `Summarizing` with their terminal state.

#### Scenario: Verbose live apply
- **WHEN** `core-ops apply --verbose` runs
- **THEN** the output contains no `Phases` section

#### Scenario: Verbose rollback
- **WHEN** `core-ops apply --rollback-to rev-1 --verbose` executes the rollback
- **THEN** the output contains `Phases` with `Resolving desired state` before `Planning`, `Applying` and `Verifying`

### Requirement: Apply summary
Human apply output SHALL end with a `Summary` heading, then one line of non-zero counts by terminal state joined by ` • ` in the order create, update, recover, restart, delete, failed, blocked, skipped, unchanged (or `0 changes` when every count is zero), then `Outcome: <label>`. The summary SHALL NOT name objects.

#### Scenario: Two creates
- **WHEN** apply creates two containers and converges
- **THEN** the summary reads `2 creates` and `Outcome: converged`

### Requirement: Apply outcome label
The apply `Outcome:` label SHALL be `converged`, `partially applied`, `blocked`, `non-converging` (repeated failure or oscillation) or `convergence failed`, following the run's convergence status, and `unknown` when there is no convergence record. No output SHALL report tolerated variance as a distinct outcome.

#### Scenario: Repeated failure
- **WHEN** convergence ends in repeated failure
- **THEN** the summary shows `Outcome: non-converging`

### Requirement: Apply exit status
When execution completes, `core-ops apply` SHALL print its full output in human or `--json` mode and then exit with status 0 if the run converged and status 1 otherwise. Errors that stop apply before that point SHALL instead produce an error diagnostic and a non-zero exit status.

#### Scenario: Failed run with JSON
- **WHEN** `apply --json` finishes execution but convergence ends in repeated failure
- **THEN** the apply document is printed and the process exits with status 1

#### Scenario: Converged run
- **WHEN** apply finishes and convergence succeeds
- **THEN** the output ends with `Outcome: converged` and the process exits with status 0

### Requirement: Explain object selection
`core-ops explain <object>` SHALL inspect the first managed object, in plan order, whose `display_id` or name equals `<object>` or whose `display_id` ends with it. When none matches, it SHALL fail with the message `managed object not found: <object>` in the `plan` error class and exit with status 1.

#### Scenario: Name selector
- **WHEN** an operator runs `core-ops explain caddy.container`
- **THEN** the output explains `container/caddy.container`

#### Scenario: Unknown object
- **WHEN** an operator runs `core-ops explain nope`
- **THEN** stderr shows `plan error: managed object not found: nope` and the exit status is 1

### Requirement: Explain JSON document
`explain --json` SHALL print an object with `view_kind` `explain`, `revision_context`, `object`, `action_or_outcome`, `causes` (the object's plan causes), `dependencies`, `dependency_context`, `metadata`, `apply_intent` and `summary`, plus `diff` when the object has one and `x_coreops` for mount and automount objects.

#### Scenario: Mount object
- **WHEN** an operator runs `core-ops explain mount/var-lib-demo.mount --json`
- **THEN** the document has `view_kind` `explain`, `object.display_id` `mount/var-lib-demo.mount` and `x_coreops.CreateMountpoint` `true`

### Requirement: Explain outcome label
Explain SHALL report `action_or_outcome` as the label the object would reach if apply ran now: `created`, `updated`, `deleted`, `recovered`, `restarted`, `unchanged`, `blocked` or `skipped`. It SHALL report `failed` when the object's current runtime verification fails, even when a create or recover action is planned, unless the object is `blocked`.

#### Scenario: Unchanged object
- **WHEN** an unchanged, healthy container is explained
- **THEN** `action_or_outcome` is `unchanged`

#### Scenario: Not yet created container
- **WHEN** a container that does not exist on the host yet is explained
- **THEN** `action_or_outcome` is `failed` because its unit is not found, and `apply_intent` states that CoreOps will create it

### Requirement: Explain dependency context
Explain `dependencies` SHALL list the object's prerequisites, dependents and blockers, sorted by `display_id`. `dependency_context` SHALL repeat each edge with the related object's explain label as `state` and its first cause summary as `reason`, or a default reason such as `declarative state matches desired state` for unchanged objects.

#### Scenario: Container with unchanged prerequisites
- **WHEN** an unchanged container depending on an unchanged network is explained
- **THEN** its dependency context lists `network/frontend.network` with state `unchanged` and reason `declarative state matches desired state`

### Requirement: Explain human layout
Human explain output SHALL print `Explain: <display_id>` underlined, then the sections `State` (`Action`, `Reason`, optional `Runtime`, `Apply intent`), `Context` (`Host`, `Target`, and `Last` when a last-applied revision exists), `Identity` (`Object`, `Type`, `Unit`), `Dependency context` grouped under `Requires`, `Used by` and `Blocked by`, `Change Context` with the diff summary, `X-CoreOps` and `Summary`, omitting empty sections.

#### Scenario: Unchanged container with revision history
- **WHEN** an unchanged `whoami.container` is explained on host `core-ops-uat` after `221145e6…` (`demo-uat-v1`) was applied and `454ac5f1…` (`demo-uat-v2`) is targeted
- **THEN** the output shows `Action: unchanged`, `Apply intent: no action planned`, `Host:   core-ops-uat`, `Target: 454ac5f1 (demo-uat-v2)`, `Last:   221145e6 (demo-uat-v1)`, `Type:   container` and `Unit:   whoami.service`

### Requirement: Explain reason and runtime lines
The human explain `Reason:` line SHALL show the object's first cause summary or, without a cause, a default reason for its label, such as `declarative state matches desired state` for `unchanged`. A `Runtime:` line SHALL appear only for `unchanged` objects, reading `not evaluated in plan`, and for `recovered` objects, reading `recovery required`.

#### Scenario: Not yet created container
- **WHEN** `caddy.container` does not exist on the host yet and is explained
- **THEN** the output shows `Action: failed`, `Reason: runtime reconciliation required: unit not found` and no `Runtime:` line

### Requirement: Explain metadata
Explain `metadata` SHALL contain `resource_type`, `managed_name` and `runtime_unit`, plus `automount_unit` for `.mount` objects. `runtime_unit` SHALL be derived from the object name: the name itself for `.service`, `.socket`, `.mount`, `.automount`, `.timer`, `.target` and `.path` objects, `<stem>-<kind>.service` for volumes, networks and pods, and `<stem>.service` otherwise, including config files. Mount and automount objects SHALL carry `x_coreops` with `CreateMountpoint` `true`.

#### Scenario: Mount metadata
- **WHEN** `mount/var-lib-demo.mount` is explained
- **THEN** `metadata.runtime_unit` is `var-lib-demo.mount` and `metadata.automount_unit` is `var-lib-demo.automount`

#### Scenario: Volume and config file units
- **WHEN** `volume/caddy-data.volume` and `config/etc/caddy/Caddyfile` are explained
- **THEN** their `runtime_unit` values are `caddy-data-volume.service` and `Caddyfile.service`

### Requirement: Explain apply intent
Explain `apply_intent` SHALL be `no action planned` for unchanged objects and otherwise a sentence stating what apply will do for the planned action, such as `CoreOps will create this object after its prerequisites are reconciled.` Explain `summary` SHALL be one sentence combining the object's `display_id`, its label and that intent.

#### Scenario: Unchanged summary
- **WHEN** an unchanged `whoami.container` is explained
- **THEN** `summary` is `container/whoami.container is unchanged and has no planned reconciliation action.`

### Requirement: Human output projects the JSON model
Human plan, apply and explain output SHALL be rendered from the same model as the `--json` document of the same run, with the same object identities, order, action meanings and counts, and SHALL NOT contain raw JSON.

#### Scenario: Failed apply in both forms
- **WHEN** an apply creates `alpha.container` and `beta.container` fails convergence
- **THEN** the human output shows `1 create`, `1 failed` and `container/beta.container`, and the JSON has exactly one `failed` event for `container/beta.container`

### Requirement: Deterministic rendering
Given the same desired state, last-applied state, host state, verification results and convergence record, plan, apply and explain SHALL render identical JSON and human output, including entry order, grouping, dependency trees, labels and event sequence numbers. Only the timing of the interactive spinner MAY vary.

#### Scenario: Repeated plan
- **WHEN** `core-ops plan` runs twice without any change in between
- **THEN** both runs print identical output

### Requirement: Rollback plan preview
`apply --rollback-to <rev> --rollback-plan-only` SHALL print `rollback target=<rev> eligibility=<Eligibility>` followed by the human plan for the rollback. With `--json` it SHALL print an object with `view_kind` `rollback_plan`, `target` holding `target_revision_id`, lower-case `eligibility`, `reason` and `scope_id`, and `plan` holding a plan document. An executed rollback SHALL print the preview and then a non-streamed apply report in human mode, and only the apply document with `--json`.

#### Scenario: JSON rollback preview
- **WHEN** `core-ops apply --rollback-to rev-1 --rollback-plan-only --json` runs for an eligible retained revision
- **THEN** stdout is one JSON object with `view_kind` `rollback_plan`, `target.eligibility` `eligible` and `plan.view_kind` `plan`

### Requirement: Error diagnostics
When a `core-ops` command fails, it SHALL print a diagnostic to stderr whose message is `<class> error: <message>`, with class `validation`, `plan`, `apply`, `verify` or `transient`, and exit with the error's status code, 1 by default. When the message matches a mount hint defined by mount-management, that hint SHALL be rendered as a help line beneath it; no other help line is emitted.

#### Scenario: Validation failure
- **WHEN** `core-ops plan` fails because two selected services define `alpha.container`
- **THEN** stderr shows `validation error: duplicate unit name: alpha.container` and the process exits with status 1

#### Scenario: Busy mount removal
- **WHEN** apply fails with a message containing `busy mount removal`
- **THEN** stderr shows `apply error: …` followed by the mount help line

### Requirement: Command-line usage errors
`core-ops` SHALL print help for `--help` on the binary and on each subcommand. It SHALL reject unknown, missing or conflicting arguments before any command runs, printing an `error:` line and a `Usage:` line to stderr and exiting with status 2. Such usage errors SHALL NOT carry a failure class.

#### Scenario: Unknown flag
- **WHEN** an operator runs `core-ops plan --bogus`
- **THEN** stderr shows `error: unexpected argument '--bogus' found` and a `Usage: core-ops plan` line, and the process exits with status 2

#### Scenario: Conflicting flags
- **WHEN** an operator runs `core-ops plan --json --verbose`
- **THEN** argument parsing rejects the combination, nothing is planned and the process exits with status 2

### Requirement: Plan entry instances
A template's `update` or `delete` entry, or its `no_op` entry when a config file it references changes, SHALL carry `instances` when the template has running instances: one object per instance with `unit` and `disposition`, sorted by `unit`. `disposition` SHALL be `keeps_old_definition` without `--restart-instances`, `restart` with it, and `stop` for a delete. No other entry SHALL carry `instances`, and instances SHALL NOT change any summary count.

#### Scenario: Default update
- **WHEN** `site-build@.container` changes while `site-build@main.service` runs and `plan --json` runs
- **THEN** the entry's `instances` is `[{"unit": "site-build@main.service", "disposition": "keeps_old_definition"}]` and `changed_count` counts the template once

#### Scenario: Update with restart preview
- **WHEN** the same host is planned with `plan --json --restart-instances`
- **THEN** the instance's `disposition` is `restart`

#### Scenario: Rollback preview
- **WHEN** `apply --rollback-to <rev> --rollback-plan-only --restart-instances` previews a rollback that changes `site-build@.container` while `site-build@main.service` runs
- **THEN** the preview's template entry carries the instance with `disposition` `restart`, in both the human and JSON reports

#### Scenario: Delete
- **WHEN** `site-build@.container` is removed from desired state while `site-build@main.service` runs
- **THEN** the template's `delete` entry has `instances` with `disposition` `stop` for `site-build@main.service`

#### Scenario: Config change on an unchanged template
- **WHEN** `/etc/site-build/env` changes, the unchanged `site-build@.container` references it, `site-build@main.service` runs, and `plan --json` runs
- **THEN** the template's entry has action `no_op` and `instances` `[{"unit": "site-build@main.service", "disposition": "keeps_old_definition"}]`

#### Scenario: No running instances
- **WHEN** `site-build@.container` changes and no instance runs
- **THEN** its entry has no `instances` field

### Requirement: Plan instance lines
Beneath a template entry with `instances`, human plan output SHALL print one indented line per instance, in `instances` order, after the entry line and before any diff evidence. The line SHALL read `instance <unit> keeps the old definition until its next start`, `instance <unit> will be restarted` or `instance <unit> will be stopped`, according to its disposition.

#### Scenario: Instance keeps the old definition
- **WHEN** `site-build@.container` changes while `site-build@main.service` runs and `core-ops plan` runs
- **THEN** beneath `[~] container/site-build@.container` the plan prints `instance site-build@main.service keeps the old definition until its next start`, followed by the `Δ content` evidence

#### Scenario: Instance stopped on removal
- **WHEN** `site-build@.container` is removed while `site-build@main.service` runs
- **THEN** beneath `[-] container/site-build@.container` the plan prints `instance site-build@main.service will be stopped`

#### Scenario: Instance line on an unchanged template
- **WHEN** a config file that the unchanged `site-build@.container` references changes while `site-build@main.service` runs
- **THEN** beneath `[·] container/site-build@.container` the plan prints `instance site-build@main.service keeps the old definition until its next start`

### Requirement: Apply attributes instance actions to the template
Apply SHALL report each stop or restart of a template instance as part of the template's entry. Live progress for that entry SHALL complete only after its instance actions; an unchanged entry stays hidden as usual. A failed instance action SHALL be reported as an execution failure of the template's entry whose message names the instance unit. Instance actions SHALL NOT add events or summary counts of their own.

#### Scenario: Restart with the flag
- **WHEN** `core-ops apply --restart-instances` updates `site-build@.container` and restarts `site-build@main.service`
- **THEN** the output shows `container/site-build@.container` `updating...` and then `updated` once the restart was queued, and the summary counts one update

#### Scenario: Instance restart fails
- **WHEN** queuing the restart of `site-build@main.service` fails during that apply
- **THEN** the failure block names `container/site-build@.container`, its message contains `site-build@main.service`, and apply exits 1

#### Scenario: Config-driven instance restart fails
- **WHEN** `core-ops apply --restart-instances` writes a config file that the unchanged `site-build@.container` references and queuing the restart of `site-build@main.service` fails
- **THEN** the failure block names `container/site-build@.container`, its message contains `site-build@main.service`, and apply exits 1

### Requirement: Plan entry activated service
The entry of a created or changed socket, or of an added or changed socket drop-in, SHALL carry `activated_service` when quadlet-artifacts Socket start and restart sequence stops and starts the service its socket activates: an object with `unit`, the runtime service name, and `disposition` `stop_start`. No other entry SHALL carry `activated_service`, and it SHALL NOT add a plan entry for the service or change any summary count.

#### Scenario: Socket changes while its service runs
- **WHEN** `traefik.socket` changes, `traefik.service` is active and `plan --json` runs
- **THEN** the `traefik.socket` entry has action `update` and `activated_service` `{"unit": "traefik.service", "disposition": "stop_start"}`, and no entry exists for `traefik.service`

#### Scenario: Socket added to a running service
- **WHEN** `app.socket` is newly added to desired state, `app.service` is active and `plan --json` runs
- **THEN** the `app.socket` entry has action `create` and `activated_service` `{"unit": "app.service", "disposition": "stop_start"}`

#### Scenario: Socket changes while its service is inactive
- **WHEN** `traefik.socket` changes and `traefik.service` is inactive
- **THEN** the `traefik.socket` entry has no `activated_service` field

#### Scenario: Only a drop-in changes
- **WHEN** `alpha.socket.d/10-listen.conf` changes, `alpha.socket` is unchanged and `alpha.service` is active
- **THEN** the drop-in's entry carries `activated_service` for `alpha.service` and the `no_op` entry of `alpha.socket` does not

#### Scenario: Two sockets activate one running service
- **WHEN** `http.socket` and `https.socket` both change and both activate the active `traefik.service`
- **THEN** both socket entries carry `activated_service` for `traefik.service`

### Requirement: Plan activated service line
Beneath an entry with `activated_service`, human plan output SHALL print one indented line `service <unit> will be stopped for the socket change and started again`, after the entry line and before any diff evidence.

#### Scenario: Socket changes while its service runs
- **WHEN** `traefik.socket` changes, `traefik.service` is active and `core-ops plan` runs
- **THEN** beneath `[~] socket/traefik.socket` the plan prints `service traefik.service will be stopped for the socket change and started again`, followed by the `Δ` evidence

### Requirement: Apply attributes activated service steps to the socket
Apply SHALL report the stop and start of an activated service as part of the first entry in plan order that carries it in `activated_service`, and live progress for that entry SHALL complete only after the start. A failed stop or start SHALL be reported as an execution failure of that entry whose message names the service. These steps SHALL NOT add events or summary counts of their own.

#### Scenario: Restart sequence succeeds
- **WHEN** `core-ops apply` updates `traefik.socket` while `traefik.service` runs
- **THEN** the output shows `socket/traefik.socket` `updating...` and then `updated` once `traefik.service` started again, shows no entry for `traefik.service`, and the summary counts one update

#### Scenario: Service start fails
- **WHEN** `systemctl start traefik.service` fails during that apply
- **THEN** the failure block names `socket/traefik.socket`, its message contains `traefik.service`, and apply exits 1

### Requirement: Plan line for a failed on-demand unit
Beneath the `no_op` entry of a failed on-demand unit, human plan output SHALL print the indented line `last run failed: <result>; on-demand units are not started by core-ops`.

#### Scenario: Failed deploy job
- **WHEN** the on-demand `site-deploy.service` failed with `Result=exit-code` and `core-ops plan` runs
- **THEN** beneath `container/site-deploy.container` in the Unchanged group the plan prints `last run failed: exit-code; on-demand units are not started by core-ops`
