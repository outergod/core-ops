# Design

## Context

The motivation is in proposal.md. This baseline was derived from these sources:

- Spec Kit feature `specs/007-explainable-reconcile-interface/`: `spec.md`, including the "Machine-Readable Output Model", the rendering invariants and the "Humane Apply & Event Rendering" amendment, plus `contracts/reconciliation-output.md`, `data-model.md`, `research.md` and `quickstart.md`.
- Requirements rerouted from other capability groups: 001-gitops-quadlet-controller FR-004, FR-012 and SC-003; 006-deterministic-reconcile FR-026, FR-027, FR-028, FR-033 and SC-002; 010-distribution-readiness FR-025; 014-config-restart-fidelity FR-005 and SC-003.
- Code: `src/cli/report.rs` (view builders and renderers), `src/cli/plan.rs`, `src/cli/apply.rs`, `src/cli/explain.rs`, `src/cli/status.rs` (revision and count rendering helpers), `src/cli/diagnostics.rs`, `src/cli/common.rs`, `src/cli/args.rs`, `src/main.rs` (output dispatch, TTY detection, spinner, exit codes), `src/core/types.rs` (view types and enums), `src/core/planner.rs` (object identity, dependency edges, classification), `src/core/validation.rs` (view validation).
- Tests: `tests/integration/test_status_contract.rs`, `test_apply_report.rs`, `test_plan.rs`, `test_deterministic_planning.rs`, `test_reconcile_provenance.rs`, `test_stateless_plan.rs`, `test_stateless_explain.rs` and `tests/unit/test_invariants.rs`.
- Manual runs of `core-ops plan` and `core-ops explain` with `--source-repo examples/01-caddy-whoami` (human and `--json`) to confirm layout, truncation and the explain outcome label.

Precedence when sources disagreed: tests, then code, then Spec Kit text.

## Goals / Non-Goals

**Goals:**
- Describe what `plan`, `apply` and `explain` print today, in both modes, accurately enough to serve as the base for later deltas.

**Non-Goals:**
- Changing any behavior, including the oddities recorded below.
- Plan classification rules (when an object is `restart`, `recover` and so on), normalization and rollback semantics. These belong to `reconciliation`.
- Persisted provenance, the detached-state plan header and explain's state-file errors. These belong to `controller-state`.
- Audit records and the `audit <path>` line. These belong to `host-agent`.

## Decisions

### D1: Human plan groups by action, not by changed/unchanged section
- **Spec now says**: entries are grouped under fixed headings Create, Update, Recover, Restart, Blocked, Delete, Unchanged, keeping plan order within each group (`Plan grouping`).
- **Alternative**: Spec Kit's "changed section in plan order, then unchanged section" (FR-002a, SC-008).
- **Why**: the code renders fixed groups. Changed objects still precede unchanged ones, so SC-008 holds, but deletes appear after blocked objects rather than in plan position.

### D2: Plan entry line has a short label, not `object [action]` plus `because …`
- **Spec now says**: `[marker] display_id <label>`. A cause line appears only for restart (`dependency changed: <id>`), recover and blocked. Create, update and delete have no human cause line (`Plan entry line`, `Plan cause line`). Apply blocks do print `because <summary>`.
- **Alternative**: FR-030b and SC-009 ("each changed object includes … at least one explicit cause").
- **Why**: code and tests (`deterministic_plan_renders_restart_with_because_and_dependency_tree` asserts the raw create/delete reasons are absent). The JSON always carries the cause.

### D3: `replace` and `skipped` are reserved values
- **Spec now says**: both are in the action vocabulary, but the planner never emits them. The cause kinds `dependency_failure`, `replacement_required`, `restart_required` and `no_change`, the event kind `object_blocked` and the diff kinds `replacement` and `deletion` are likewise never emitted (see D20 for `deletion`).
- **Alternative**: FR-004 and FR-016 treat them as live classifications.
- **Why**: the planner has no code path that produces them. Human plan output has no Replace or Skipped group, which is consistent with this.

### D4: "Unified diff" text is a full before/after listing
- **Spec now says**: `--- previous` / `+++ desired`, then every host line prefixed `- ` and every desired line prefixed `+ `, without hunks or context. "previous" is the current host content, not last-applied state (`Line-based diff text`).
- **Alternative**: FR-008's "unified diff".
- **Why**: that is what the code produces. Naming it a unified diff would mislead consumers that parse hunks.

### D5: Apply JSON is one post-run document with synthesized phases
- **Spec now says**: `apply --json` prints one document after the run. `phases` is a fixed 12-event sequence whose only variable state is `convergence_check`. `events` are derived from plan entries plus convergence and verification results (`Apply JSON document`, `Apply phase events`, `Apply execution events`).
- **Alternative**: Spec Kit amendment §2.3/§3 (structured JSON or JSONL events streamed during apply) and FR-012 (phases exposed as they happen).
- **Why**: the code builds the view after `reconcile_apply_with_retry` returns. Specifying streaming or real phase timing would describe behavior that does not exist.

### D6: Phases are not narrated live, even with `--verbose`
- **Spec now says**: live human apply never shows phases. Only the non-streamed report printed for `apply --rollback-to … --verbose` contains a `Phases` section (`Apply phase narration`).
- **Alternative**: FR-012 and SC-003 (phases visible live), or amendment §9 (phases hidden by default and shown with verbose).
- **Why**: `main.rs` always streams human apply output, and the streaming renderer has no phase output. Only the rollback path prints the pre-rendered verbose report. SC-003 is recorded as superseded by the amendment and this requirement. The verbose-live gap is listed as a concern.

### D7: No result view on the CLI; the outcome is the apply `Outcome:` line
- **Spec now says**: the convergence outcome appears as `Outcome: <label>` with labels `converged`, `partially applied`, `blocked`, `non-converging`, `convergence failed` or `unknown` (`Apply outcome label`). The apply JSON has no outcome field. Consumers can only infer convergence from the `convergence_check` phase state.
- **Alternative**: specify `ResultOutput` (`view_kind` `result`, `outcome` enum with `converged_with_tolerated_variance`, `ResultSummary` with `failed_count`), which `src/cli/report.rs` builds and tests exercise.
- **Why**: no command prints the result view. `apply_with_report` computes `result_machine_report` and discards it. A spec for an unobservable document would make the baseline claim something operators cannot see. FR-017, FR-018 and FR-023 are mapped with notes, and FR-026 (tolerated variance) is unbuilt.

### D8: Apply JSON `summary` carries plan counts
- **Spec now says**: `changed_count`, `unchanged_count`, `blocked_count`, `skipped_count`, `total_count` from the plan. Failures are visible only as `failed` events (`Apply JSON document`).
- **Alternative**: FR-018's run summary including failed counts.
- **Why**: code. The human summary does count `failed`.

### D9: `impacted_objects` lists the failed object's own dependencies
- **Spec now says**: failed and blocked events list the entry's prerequisite and blocker objects (`Apply failure event detail`).
- **Alternative**: FR-015's "downstream impact on related objects", that is, dependents.
- **Why**: code. The field name suggests downstream objects, but the content is upstream. This is listed as a concern.

### D10: Explain reports a projected outcome label, including `failed` for unverified objects
- **Spec now says**: `action_or_outcome` is the label the object would reach if apply ran now. It is `failed` whenever current runtime verification fails, including for objects whose plan action is `create` or `recover` (`Explain outcome label`).
- **Alternative**: FR-025's "planned or actual action" (for example `create`) and the Spec Kit example `action_or_outcome: "restart"`.
- **Why**: explain feeds pre-apply verification results into the apply projection. A manual run against `examples/01-caddy-whoami` on an empty host prints `Action: failed` for `container/caddy.container`. Tests cover only the unchanged and empty-verification cases. This is listed as a concern because it is probably unintended.

### D11: Extra fields beyond the Spec Kit contract
- **Spec now says**: `revision_context.scope_id`, and in explain `dependency_context`, `metadata`, `x_coreops`, `apply_intent` and `summary`. `history` and `notes` are never emitted. Plan `unchanged` and `total_count` are always present.
- **Alternative**: the minimal field lists in `contracts/reconciliation-output.md`.
- **Why**: code and tests (`result_and_explain_output_expose_required_fields`, `explain_output_supports_single_object_inspection_with_mount_metadata`).

### D12: Cause kinds follow drift records first
- **Spec now says**: when the planner recorded drift, the cause is `drift` or `runtime_variance` with details, even for creates (a fresh host yields `drift` / `object missing from actual state`). Otherwise the cause kind follows the action (`Plan entry causes`). A restart caused by a removed config file has no `source_object` (`Restart cause names its trigger`).
- **Alternative**: Spec Kit examples that show `desired_change` for creates and updates.
- **Why**: code. Confirmed by the manual `plan --json` run.

### D13: Dependency tree visibility rule
- **Spec now says**: show `requires` when a prerequisite is not `no_op` or a blocker exists, never for recover entries by default, and always with `--verbose` (`Plan dependency tree`).
- **Alternative**: Spec Kit's "only when it helps explain a non-no-op action". The amendment allowed a full tree in verbose mode.
- **Why**: the code's concrete rule. It is consistent with the Spec Kit intent but more specific.

### D14: Behavior with no FR, documented from code
- **Spec now says**: unconditional ANSI styling (`ANSI styling`), the interactive spinner (`Interactive live apply`), field diff rendering with 120-character truncation, the 6-line diff truncation, the rollback preview (`Rollback plan preview`), error diagnostics with mount hints (`Error diagnostics`), the explain selector's suffix matching (`Explain object selection`) and the explain `Reason:`/`Runtime:` lines (`Explain reason and runtime lines`).
- **Alternative**: leave them unspecified.
- **Why**: they are externally observable, and later changes need a baseline to modify. The amendment's TTY and non-TTY rule (§5.3) matches the code.

### D15: Structured event replay is not specified
- **Spec now says**: nothing.
- **Alternative**: amendment §13 (replay structured events into human output, including from journald).
- **Why**: a library renderer exists (`render_apply_output_from_events`, test `structured_apply_events_can_be_replayed_into_humane_output`), but no CLI path or journald consumer uses it.

### D16: Ownership boundaries
- **Decision**: classification semantics (FR-004a, FR-004b, FR-004d, FR-004f), anchoring on the immutable revision (FR-020b) and diff normalization (FR-029) are rerouted to `reconciliation`. Persistence of the last-applied selector is a `controller-state` concern. This spec covers only how retained values surface in `revision_context` and headers (FR-020a, FR-020f).
- **Alternative**: keep them here because they define "action meaning".
- **Why**: the capability map assigns plan semantics to `reconciliation` and persisted state to `controller-state`. Duplicating them would create two sources of truth.

### D17: `restarted` is derived from the plan and verification, not from executed restarts
- **Spec now says**: a `restart` entry reports `restarted` unless the convergence record lists it as failed or its verification failed (`Restarted state derivation`). A planned restart that apply skipped still reports `restarted` if verification passes.
- **Alternative**: 014-config-restart-fidelity FR-005 and SC-003 (`restarted` only when a restart was actually executed and succeeded).
- **Why**: the plan marks a dependent consumer `restart` regardless of its runtime state, but apply only restarts units that were active before apply. An inactive socket-activated service verifies as healthy while its sockets listen, so it reports `restarted` with no restart executed. Tests cover the executed and failed cases (`config_file_change_report_shows_restarted_when_restart_executed`, `config_file_change_report_shows_failed_when_restart_fails`). This is listed as a concern.

### D18: Failure classes have no documented recovery expectations
- **Spec now says**: diagnostics name the failure class (`Error diagnostics`). Clap usage errors exit with status 2 and carry no class (`Command-line usage errors`).
- **Alternative**: 001-gitops-quadlet-controller FR-012 ("document recovery expectations for each class") and 010-distribution-readiness FR-025 ("actionable error messaging").
- **Why**: only mount errors carry a recovery hint. The `attempts: N, retryable: …` hint exists in `src/cli/diagnostics.rs`, but no command uses it. No document describes recovery for each class. The spec states the class labels and hints that exist and nothing more.

### D19: `no_op` entries can carry a drift cause
- **Spec now says**: a `no_op` entry has no cause unless the planner recorded drift for the object, in which case it carries that `drift` cause. The usual trigger is a host that already matches a new desired state while last-applied state is older (`Plan entry causes`).
- **Alternative**: "no_op entries have no causes", as the first draft of this baseline and the Spec Kit contract said.
- **Why**: the cause builder checks drift records before the action, and the planner records `expected_change` drift when desired equals host but differs from last-applied. Plan validation only requires causes for non-`no_op` entries, so nothing rejects this. The fixture in `deterministic_plan_hides_historical_diffs_when_actual_already_matches_desired` hits this path for the config entry.

### D20: Delete entries carry no diff
- **Spec now says**: `diff` appears only when the host object differs from the desired object. Delete entries have no desired object, so they never carry a diff, and `diff.kind` `deletion` is never emitted. `diff.details` lists every desired field whose value differs from either the host or the last-applied value (`Plan entry diff`). Apply diff evidence for `deleted` objects is therefore always empty.
- **Alternative**: the first draft's "`deletion` for delete" and "each differing field".
- **Why**: the planner builds delete actions with an empty semantic diff, and builds field diffs by comparing each desired field against both host and last-applied values.

### D21: Execution failures abort apply; failure blocks are split by phase
- **Spec now says**: `Apply failure block` holds the common block shape. `Execution failure aborts apply` covers a failed host operation: the live block says `failed during Applying` with the normalized error, then apply stops with an `apply error:` diagnostic, no `Summary` and no JSON document. `Post-run failure block` covers convergence and verification failures, which say `failed during Verifying`. `Apply exit status` now distinguishes completed runs (exit 0 or 1 after full output) from errors that stop apply early.
- **Alternative**: the first draft's single block that chose `Applying` or `Verifying` and dropped bare systemd messages in every case, plus an exit-status rule that assumed output was always printed.
- **Why**: an apply-step error propagates out of the retry loop and aborts the command. Only the live renderer normalizes `systemd command failed`. Post-run blocks print the failure cause summary verbatim, and their phase is always `convergence_check`.

### D22: `runtime_unit` and suggested checks use a name-derived unit, even for config files
- **Spec now says**: `runtime_unit` and the `systemctl`/`journalctl` checks use a unit name derived from the object name. Config files get `<stem>.service`, for example `Caddyfile.service` (`Explain metadata`, `Apply failure block`).
- **Alternative**: the first draft's "the systemd unit that runs the object".
- **Why**: the derivation is purely by extension. For config files it names a unit that usually does not exist. This is listed as a concern.

## Risks / Trade-offs

- [Baseline enshrines oddities: D6, D9, D10, D17, D19, D22 and the unused result view] → Each is a separate requirement title, so a fix is a small MODIFIED delta. They are also listed for reviewers.
- [Overlap with sibling baselines: rollback preview vs `reconciliation`, the detached header vs `controller-state`] → The rollback preview is specified here as an output format only. The detached header is left to `controller-state`.

## Constitution Check

- **10 Tests define the contract**: the baseline documents existing behavior, cites tests as evidence and changes no code. **VM-scenario exemption**: no host-visible behavior changes, so no accepted scenario is added.
- **13 Release governance and intent**: `Intent: none`. Only `openspec/` files change, and none of them is a shipped input.
