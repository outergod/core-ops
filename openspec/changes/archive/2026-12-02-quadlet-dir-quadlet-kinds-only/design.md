# Design

## Context

See proposal.md (Why). `read_quadlet_dir_inner` (`src/io/quadlet.rs`) walks the Quadlet directory recursively and keeps every file `load_quadlet_file` accepts, except `.service`. `diff_workloads` (`src/core/diff.rs`) indexes desired and observed workloads by `systemd_unit_name` in a `BTreeMap`, so a duplicate key overwrites the earlier entry without notice. Desired state already rejects duplicates (`duplicate unit name`, `src/core/validation.rs`); observed state does not.

## Goals / Non-Goals

**Goals:**
- Every observed object comes from exactly one host file, and that file is in the directory where core-ops writes its kind.

**Non-Goals:**
- Changing which part of the Quadlet directory core-ops owns. That is `quadlet-managed-root`.
- Removing stray native files. They are not core-ops's files.

## Decisions

### D1. Skip native kinds with a warning
Native unit files in the Quadlet directory are skipped with `native unit in quadlet directory: <file>`, like `.service` today.
- *Alternative*: observe them and plan their removal. Rejected: core-ops never writes native units there, so these files belong to someone else. Removing them would stop the real unit of the same name.
- *Alternative*: skip them silently. Rejected: a misplaced file the operator may have meant to deploy deserves a log line.

### D2. Duplicate observed unit names fail planning
Before indexing, workloads observed in the Quadlet directory are checked for duplicate runtime unit names. A duplicate fails planning with `duplicate observed unit: <unit>: <path> and <path>`, a plan-class error, before any side effect.
- *Alternative*: prefer the top-level file, mirroring the Quadlet generator's precedence. Rejected: the precedence between subdirectories is not documented. Guessing it would make the plan describe a different file than the one systemd runs.
- *Alternative*: also compare against native units in the systemd unit directory. Rejected: a native `app.service` replacing a leftover `app.container` is a migration. The diff keys these by file name, so they do not collide, and the plan already removes the container.

## Risks / Trade-offs

- [A host where core-ops removed a stray native file from the Quadlet directory in the past now keeps such files] → No runtime effect, since the generator ignores them. The warning names each one.
- [A host with duplicate Quadlet files in subdirectories stops converging] → Intended. The error names both paths, and the operator removes one.

## Constitution Check

- **4 Explicit effects and failure**: duplicates fail loudly instead of being dropped.
- **5 Idempotence and convergence**: a stray file can no longer flip the plan between runs.
- **7 Observability**: misplaced native files are logged by name.
- **8 Safe defaults**: core-ops no longer touches native files it never wrote.
- **9 Conservative public evolution**: narrows the observed set. No CLI or format change, so patch.
