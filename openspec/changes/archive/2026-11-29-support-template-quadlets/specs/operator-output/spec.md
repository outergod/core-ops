# Spec Delta

## MODIFIED Requirements

### Requirement: Plan JSON document
`plan --json` SHALL print an object with `view_kind` `plan`, `revision_context`, `summary` and `entries`, and no other top-level field. `entries` SHALL hold one entry per managed object in deterministic plan order, including unchanged objects and objects to delete. Each entry SHALL have `object`, `action`, `causes`, `dependencies`, `order_index` (0-based and consecutive), `unchanged` (true only for `no_op`) and, when applicable, `diff` and `instances`.

#### Scenario: Update and dependent restart are separate entries
- **WHEN** a config file changes and a container that depends on it must restart
- **THEN** `entries` holds one `update` entry for the config file and one `restart` entry for the container, each with its own causes

#### Scenario: No legacy diff list
- **WHEN** `plan --json` runs
- **THEN** the document has no top-level `diffs` field

#### Scenario: Template update with a running instance
- **WHEN** `site-build@.container` changes while `site-build@main.service` runs
- **THEN** the template's entry has action `update` and an `instances` array, and no entry exists for `site-build@main.service`

## ADDED Requirements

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
