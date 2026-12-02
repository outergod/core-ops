# Design

## Context

See proposal.md (Why). Exit statuses in use: 0 success, 1 for any `core-ops` error (operator-output/Error diagnostics), 2 for argument errors from clap (operator-output/Command-line usage errors). The plan summary already counts entries by class (operator-output/Plan summary counts): `changed_count` excludes `no_op`, `blocked` and `skipped`.

## Goals / Non-Goals

**Goals:**
- One command answers "would apply change this host?" without parsing output.

**Non-Goals:**
- Changing `apply` or `agent` exit statuses.
- Distinguishing kinds of change by exit status. The JSON summary already does that.

## Decisions

### D1. Opt-in flag, status 3 for pending changes
`--detailed-exitcode` makes a successful plan exit 3 when `changed_count + blocked_count > 0`, else 0.
- *Why opt-in.* Existing scripts treat any non-zero status from `plan` as failure.
- *Why 3.* 1 and 2 are taken, and a check must tell "changes pending" apart from "the plan failed" and "you called it wrong". Terraform's `-detailed-exitcode` uses 2 for changes, but here 2 already means a usage error.
- *Alternative*: a `--check` flag that exits 1 on changes, like `git diff --exit-code`. Rejected because 1 would then mean both "changes" and "error".
- *Alternative*: separate statuses for changes and blocked entries. Rejected for now: a blocked entry also means the host does not match desired state, and the summary says why.

### D2. Status follows the printed plan
The status is computed from the same summary that is printed, after printing, so the output and the status can never disagree.

## Risks / Trade-offs

- [The deterministic plan and the executed actions can diverge] → Known divergences are fixed by their own changes (for example `network-change-recreates`). The status deliberately reflects what the operator sees.

## Constitution Check

- **4 Explicit effects and failure**: pending changes, errors and usage errors have distinct statuses.
- **7 Observability**: the answer to "is this host converged?" is available without parsing.
- **8 Safe defaults**: opt-in. Default behavior is unchanged.
- **9 Conservative public evolution**: additive flag, so minor.
