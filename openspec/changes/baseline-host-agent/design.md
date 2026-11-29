# Design

## Context

See proposal.md for motivation. This baseline was derived from the frozen Spec Kit feature `specs/002-systemd-agent/` (`spec.md`, `contracts/systemd-units.md`, `contracts/systemd/core-ops.{service,timer}`, `data-model.md`, `research.md`, `quickstart.md`) and verified against:

- Code: `src/cli/agent.rs`, the `Agent`, `Plan` and `Apply` arms plus `init_logging` in `src/main.rs`, `src/cli/args.rs` (`AgentArgs`), `src/io/lock.rs`, `src/core/errors.rs` (`RunLockError`), `src/core/audit.rs`, `src/io/audit.rs`, `src/core/reconcile.rs` (`reconcile_apply_with_retry`, `convergence_summary`), `src/cli/apply.rs` (`apply_with_report`), `src/cli/plan.rs`, `systemd/core-ops.service`, `systemd/core-ops.timer`.
- Tests: `tests/integration/test_agent_service.rs`, `tests/integration/test_agent_lock.rs`, `tests/integration/test_systemd_units.rs`, `tests/integration/test_journald_audit.rs`, `tests/integration/test_journald_unavailable.rs`, `tests/unit/test_agent_state.rs`, `tests/unit/test_audit.rs`, `tests/integration/test_plan.rs`, `tests/integration/test_stateless_plan.rs`, `tests/integration/test_stateless_apply.rs`.

Precedence: tests > code > later Spec Kit feature > earlier feature > docs. Where the text of `002-systemd-agent` and the code disagree, the spec follows the code.

**Goals:** describe today's observable agent, systemd-unit and audit behavior.

**Non-Goals:** artifact kinds, ordering, verification semantics and idempotence (rerouted to `quadlet-artifacts` and `reconciliation`); status-file schema and lifecycle (`controller-state`); report rendering (`operator-output`); shipping the units in release artifacts (`distribution`).

## Decisions

### D1. The service invokes `core-ops agent`, not `apply --repo --rev`
- Spec now: `Systemd Service Unit` runs `/usr/bin/core-ops agent` with no repository arguments; the agent reads repository and ref from the state file written by `core-ops init`.
- Alternative: the 002 contract (`contracts/systemd-units.md` and `contracts/systemd/core-ops.service`) requires the service to call the CLI with explicit `--repo`/`--rev` from `CORE_OPS_REPO`/`CORE_OPS_REV`.
- Why: those flags were removed by the controller-state lifecycle work (015); `tests/integration/test_systemd_units.rs::systemd_service_does_not_reference_removed_flags` asserts their absence.

### D2. Timer overlap is prevented by systemd plus a lock file, not a timer property
- Spec now: `Systemd Timer Unit` states the actual schedule (`OnBootSec=5min`, `OnUnitActiveSec=5min`, `Persistent=true`). Overlap protection is specified as reconciliation `Agent run lock`.
- Alternative: the 002 contract says the timer "must not allow overlapping runs; re-triggers only after the previous run finishes" as a timer property.
- Why: the timer file has no such setting; non-overlap comes from systemd not restarting an activating oneshot unit and from the agent's exclusive lock file. Only the lock is core-ops behavior, so only it is specified.

### D3. The run lock is agent-only and has no stale-lock recovery
- Spec now: the lock is taken only by `core-ops agent` (default `/run/core-ops/agent.lock`, `pid=<pid>` content), after state checks; an existing file blocks runs until removed.
- Alternative: FR-010 implies all reconcile runs are mutually exclusive; data-model `RunLock` has `lock_id`, `acquired_at`, `owner`.
- Why: `core-ops apply` takes no lock (`src/cli/agent.rs` is the only user of `FileRunLock`), and the file records only the pid. Documenting the stale-lock behavior keeps the spec honest. This baseline does not judge whether that is desirable.

### D4. Audit events cover completed runs only
- Spec now: `Audit Event Emission` emits one event per run that produces an outcome; runs that abort with an error (lock held, repository unavailable, plan or apply error) emit no event and report only a stderr diagnostic.
- Alternative: SC-002/SC-003 say 100% of runs, and 100% of failed runs, emit a journald audit event with run_id, plan summary, failed artifacts and reason.
- Why: `run_agent` returns the error before building the event. Under systemd the stderr diagnostic still reaches the journal as plain unit output, but not as a structured audit event.

### D5. Journald is a best-effort sink gated on stderr
- Spec now: `Journald Audit Sink`: records go to journald only when stderr is connected to the journal; otherwise they are discarded without failing the command.
- Alternative: FR-002 says "emit operational audit events to journald when running under systemd", without saying what happens otherwise; the edge case "journald unavailable" was left open.
- Why: `init_logging` installs the journal logger only when stderr is connected to the journal; `tests/integration/test_journald_unavailable.rs::journald_unavailable_does_not_fail_emit` pins the non-failing behavior.

### D6. Audit events are emitted by plan and apply too
- Spec now: `Audit Event Emission` covers `plan`, `apply` and `agent`.
- Alternative: 002 scopes the audit events to the agent "when running under systemd".
- Why: all three call the same emitter. Keeping the audit contract in one capability avoids splitting it across `operator-output` and `host-agent`.

### D7. Audit event shape follows the code, not the data model
- Spec now: `Audit Event Fields` lists the 18 JSON keys the code writes, including the provenance keys added by later features (004 provenance, 017 stateless provenance), and `Audit Event Journal Target` documents the `audit` / `audit.provenance` / `audit.mount` routing.
- Alternative: data-model `AuditEvent` lists `run_id, plan_id, action_count, summary, timestamp`.
- Why: the code writes no `timestamp` key (journald stamps entries itself) and writes many more keys. The routing is undocumented in Spec Kit but is part of the observable journal contract (`TARGET` field).

### D8. Audit record files are part of this capability
- Spec now: `Audit Record Files` and `Agent Convergence Summary File` describe the `--audit-dir` / `CORE_OPS_AUDIT_DIR` outputs, including the `audit:<run_id>.log` name and line format. `CORE_OPS_AUDIT_DIR` is read only by `agent`, not by `plan` or `apply`. The convergence summary is always written for completed agent runs, because the retry loop always produces a convergence record.
- Alternative: leave them unspecified. 002 mentions only an "optional audit export path", and later features treat `--audit-dir` as a flag (017 FR-012) without defining the file format.
- Why: the files are observable, and no other capability owns their format. The diff count is specified only as `diffs <n>`. Plan records carry the planner's diffs, while apply and agent records currently always write `diffs 0`. That is a quirk this baseline does not pin.

### D9. Non-agent FRs of 002 are rerouted or superseded
- Spec now: FR-003 and FR-005 (artifact kinds, placement, per-kind verification and no enable/disable) go to `quadlet-artifacts`. FR-004 (ordering), FR-008 and SC-004 (idempotence) go to `reconciliation`. FR-006 (scope limited to Quadlet/systemd) is superseded by managed config payloads (003-layered-overrides/FR-012) and native mount management (005). FR-007 (host config directories never managed as independent objects) is superseded by managed config roots (003-layered-overrides/FR-015).
- Alternative: specify them here.
- Why: the capability map assigns them elsewhere. Restating them here would duplicate requirements.

### D10. SC-001 is not a runtime requirement
- Spec now: nothing.
- Alternative: specify a 2-minute run budget.
- Why: "95% of scheduled runs within 2 minutes" is a fleet statistic. `tests/integration/test_performance.rs::reconcile_apply_completes_under_budget` only checks one stubbed 50-artifact apply under 120 s, which is a test guard, not a contract the controller enforces.

### D11. Journal routing to `audit.mount` is reachable only from `plan` today
- Spec now: `Audit Event Journal Target` states the routing rule, and its mount scenario uses `core-ops plan` (summary `planned mount-backed changes`).
- Alternative: a scenario with an apply summary such as `mount degraded`, which is what `tests/integration/test_journald_audit.rs::journald_audit_mount_payloads_cover_success_degraded_and_busy_removal` builds by hand.
- Why: `apply` and `agent` overwrite the run summary with the retry-convergence summary (`converged`, `partial convergence`, `blocked prerequisites`, `repeated failure detected`, `oscillation detected`, `verification failed`). None of these contains `mount`, so a CLI apply or agent run never logs to `audit.mount`. The spec states only what the CLI can produce.

### D12. `failure_class` on failed apply and agent outcomes is always `verify`
- Spec now: `Failed Run Audit Event` says the field carries the run's failure class, and that failed apply and agent outcomes carry `verify`.
- Alternative: list the full vocabulary (`validation`, `plan`, `apply`, `verify`, `transient`) as possible values for failed runs.
- Why: the retry loop sets `verify` for every non-success outcome. Other classes appear only on errors that abort before an outcome exists, and those runs emit no event (D4).

### D13. Stateless apply provenance is specified on its own
- Spec now: `Stateless Apply Audit Provenance` lists the synthetic values: generation `1`, status `success` or `failed`, applied revision only on success, controller version and revision `null`.
- Alternative: one clause in `Audit Event Provenance` ("path-based source provenance and the run outcome").
- Why: that clause was too vague to test. `tests/integration/test_stateless_apply.rs::synthetic_stateless_provenance_reflects_run_outcome` pins the concrete values.

### D14. Error paths of the state read and the lock are part of the contract
- Spec now: an unreadable (but existing) state file fails with `state io error`. Failing to create the lock for reasons other than "exists" fails with `run lock io error`. A failed lock removal after a completed run fails the agent with exit 1 and suppresses the audit event.
- Alternative: specify only the corrupt-state and lock-held paths, as 015 and 002 do.
- Why: these are distinct, observable exit-1 paths in the agent. Leaving them out would leave the failure surface underspecified.

## Risks / Trade-offs

- [No VM scenario exercises the agent, timer or journald] → Recorded in tasks.md as a known gap. This baseline only describes behavior and adds none.
- [Stale-lock and missing-audit-on-abort behavior are now documented as the contract] → Any fix arrives as a MODIFIED delta with its own release intent.

## Constitution Check

- 10 Tests Define the Contract: the baseline documents existing behavior and cites the tests that pin it. VM-scenario exemption: no host-visible behavior changes, because this change edits documentation only.
- 13 Release Governance and Intent: `Intent: none`, because nothing releasable changes.
