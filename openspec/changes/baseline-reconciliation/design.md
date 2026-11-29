# Design

## Context

See proposal.md for why this change exists. The baseline was built from these sources:

- Spec Kit history: `specs/006-deterministic-reconcile/` (spec.md, data-model.md, research.md, contracts/rollback.md, contracts/structured-diff.md) and `specs/014-config-restart-fidelity/` (spec.md, including Verification Guidance and Clarifications). IDs rerouted from other capability groups: 001-gitops-quadlet-controller (FR-002, FR-006, FR-007, FR-010, SC-002, SC-005), 002-systemd-agent (FR-004, FR-008, SC-004), 003-layered-overrides (FR-015 to FR-018), 007-explainable-reconcile-interface (FR-004a/b/d/f, FR-020b, FR-029), 015-controller-state-lifecycle (FR-014, FR-015, SC-005) and 016-source-repository-layout (SC-005).
- Code: `src/core/planner.rs`, `src/core/diff.rs`, `src/core/reconcile.rs`, `src/core/retry.rs`, `src/core/verify.rs`, `src/core/evaluate.rs` (dependency extraction and desired snapshots), `src/core/boundaries.rs`, `src/io/apply.rs`, `src/io/observed.rs`, `src/io/lock.rs`, `src/io/state.rs` (deterministic state, retention, rollback eligibility), `src/cli/apply.rs`, `src/cli/agent.rs`, `src/main.rs` (apply and rollback dispatch), and `src/cli/args.rs`.
- Tests: `tests/unit/test_planner.rs`, `tests/unit/test_invariants.rs`, `tests/unit/test_rollback_detached.rs`, and the integration tests `test_plan.rs`, `test_deterministic_planning.rs`, `test_convergence.rs`, `test_retry.rs`, `test_rollback.rs`, `test_rollback_lifecycle.rs`, `test_reconcile_apply.rs`, `test_idempotence.rs`, `test_no_enable_disable.rs`, `test_config_cleanup.rs`, `test_config_roots.rs`, `test_mount_failures.rs`, `test_performance.rs`, `test_ordering.rs` and `test_agent_lock.rs`. Also the VM scenario `tests/fixtures/verification/scenarios/accepted-config-change-restart.yaml`.

Precedence when sources disagreed: tests, then code, then the later Spec Kit feature, then the earlier one, then docs. Each requirement-to-source mapping is recorded in `specs/LEDGER.md`.

## Goals / Non-Goals

**Goals:**

- Describe what reconciliation observably does today. Requirement titles are stable `reconciliation/<title>` identifiers.

**Non-Goals:**

- Fixing the gaps listed below. Each needs its own change, with a release intent.
- Covering rendering of plan, apply and explain output (operator-output), status.json schema and lifecycle (controller-state), kind-specific lifecycle such as socket activation (quadlet-artifacts), and mount preparation and removal (mount-management).

## Decisions

### D1. Two planners are specified, not one three-way planner
006 FR-001 and FR-005 require every reconciliation decision to use desired, last-applied and actual state. The code has two planners. The executable plan, which apply runs, diffs desired against observed only. The deterministic plan, which plan/apply output, drift and rollback use, takes all three inputs, but it classifies actions from desired versus observed alone. The baseline only affects drift categories, reasons and semantic diffs. The spec says this (Desired versus observed diff, Deterministic action classification). FR-005 is ledgered `unbuilt`.
Alternative: specify the three-way decision model from 006. Rejected because the code does not do it.

### D2. No formatting normalization
006 FR-003 requires normalization to remove non-semantic formatting differences. Snapshots compare contents byte for byte, so a whitespace-only edit is classified update. The executable diff also compares whole workloads. The spec says this (Normalized snapshots, scenario "Formatting difference is a change"). FR-003 is `unbuilt`. Stripping the managed marker from socket units is quadlet-artifacts behavior and is not specified here.
Alternative: describe the snapshot as "canonical". Rejected because it would imply formatting tolerance that does not exist.

### D3. The class vocabulary differs from 006
006 FR-010 lists create, update, delete, replace, no-op and blocked. The code adds recover (runtime-only failure) and restart (a dependency changed, or a referenced config was removed). It never emits replace; replace appears only in the output enum and in rollback reason wording. The spec lists the classes that are produced. FR-014 (replace semantics) is `unbuilt`.
Alternative: specify replace as reserved. Rejected; the spec states behavior, not vocabulary.

### D4. Blocked means a missing dependency only, and cycles fail the whole plan
006 FR-009 and FR-015 allow cycles to be reduced or marked blocked. The code rejects any cycle in the desired or the observed graph with `semantic dependency cycle detected` and has no reduction rule. Blocked applies only when a dependency is missing from the desired snapshot. Dependency refs are filtered to desired objects and managed config paths, so blocked rarely occurs from a real repository. It mostly arises from retained or synthetic snapshots. A blocked action's reason text does not name the missing dependency; the dependency context in the output does.
Alternative: specify cycle-blocked actions. Rejected because a cycle aborts planning instead.

### D5. All dependency edges are labelled explicit
006 FR-008 asks for explicit and implicit dependencies. Edges are derived from unit directives (`EnvironmentFile=`, `Volume=`, `Network=`, `Sockets=`, `After=`, `Requires=`, `Wants=`) and from declared mount dependencies. All of them carry kind explicit and reason `declared dependency`; the implicit kind is never emitted. The spec lists the directives and the label.
Alternative: call directive-derived edges implicit. Rejected because the output labels every edge explicit.

### D6. Executable order is kind rank, not graph order
006 FR-012 asks for dependency-aware execution order. Apply orders diffs by a fixed kind rank, with removes in reverse rank, and breaks ties by name. Start and restart actions are deferred until all file actions are done. The topological order is used only by the deterministic plan. Both orders are specified as written.
Alternative: specify graph order for execution. Rejected because apply does not use it.

### D7. Config restarts are gated on active runtime state for every diff kind
014 FR-001 says to restart consumers that are "present in the observed state". The final code, which the tests cover, restarts only consumers whose runtime unit is active. This applies to add, change and remove alike. Stopped services stay stopped, and new containers rely on their own start (`config_file_change_no_restart_for_stopped_container`, `config_file_remove_no_restart_for_stopped_container`, `config_file_add_no_restart_for_stopped_container`). The spec follows the tests. 014 FR-002 names `dependent_refs`. The code uses the same directive extraction that builds the dependency graph, and for removals it adds back the removed path so the consumer is still detected. This is not observable, so the spec states the reference rule (`EnvironmentFile=` path, `Volume=` source or parent). Deduplication is per workload and per plan. It is not a global "one restart per unit" rule, because a socket can still be restarted both by its own change and by a drop-in change.
Alternative: follow the 014 FR-001 text ("present in observed"). Rejected because tests take precedence.

### D8. FR-007 of 014 was overtaken
014 FR-007 forbids changing deterministic classification. Later code added a pass that classifies a consumer as restart when a config path it references is deleted, so plan output matches what apply executes. The spec records the current behavior (Dependency-driven restart classification). FR-007 is ledgered `process`, as a constraint on that change only.

### D9. Retry is per invocation, and oscillation cannot be reached from the CLI
006 FR-025a asks for a fixed budget per object set and failure pattern, after which automatic retry stops and an operator must intervene. The budget is 3 attempts inside one `apply` or `agent` run. Attempt history is not carried across runs. Every agent tick starts fresh, and `can_continue = false` is recorded but nothing enforces it. Oscillation needs four alternating signatures, so the 3-attempt CLI budget can never reach it; only the evaluator logic is exercised (`test_retry.rs`). Errors while executing actions abort the run without retry. The spec states all of this. `run_with_retry` for transient errors exists in the library but is not on the apply path, so it is not specified.
Alternative: specify cross-run intervention. Rejected because it is not implemented.

### D10. The convergence record holds verification targets, not actions
006 FR-022 and contracts/rollback.md describe completed actions, failed actions and remaining drift. The record's `completed_actions` and `failed_actions` hold the targets that passed or failed verification. Remaining drift is not recorded. The status `partial` exists in the type but apply never produces it; only the discarded rollback-preview record uses it. An action-execution error produces no record at all. The spec lists the persisted fields and the statuses apply produces.
Alternative: list every status in the type. Rejected because `partial` never reaches `deterministic-state.json` from apply.

### D11. Rollback re-evaluates the repository at the target revision
contracts/rollback.md and 006 FR-019 describe reconciling toward the retained snapshot. The retained snapshot decides eligibility and drives the preview plan. Execution, however, loads the source repository at the target revision and runs the normal apply path. After success, the controller is set to Detached. Retention keeps the 10 most recent successful snapshots, counted across all scopes in the file. Older ones are marked not retained but stay in the file. Eligibility looks up a snapshot by revision first, then checks scope, then retention. The spec follows the code. The Detached transition is described here because rollback triggers it; the Detached lifecycle itself belongs to controller-state.

### D12. Structured diff and explainability go to operator-output
006 FR-026/027/028/033, SC-002, and 014 FR-005/SC-003 concern output content and how it is rendered. contracts/structured-diff.md already defers to the 007 output contract. They are ledgered `reroute: operator-output`. On 014 FR-005: apply reports `restarted` when an object's deterministic class is restart and its verification passes. That is derived from verification, not from execution events, as 014 FR-005 itself allows.
Alternative: specify output content here. Rejected because operator-output owns rendering.

### D13. The run lock belongs to the agent only
The capability map puts locking here. Only `core-ops agent` takes `/run/core-ops/agent.lock` (overridable with `--lock-path`); `core-ops apply` never takes it. The lock is a create-exclusive file. A crashed agent leaves it in place, and every later run then fails with `run lock already held` until someone deletes the file. The spec states the lock as it is.
Alternative: specify stale-lock recovery. Rejected because none exists.

### D14. Config roots come from current desired state only
003 FR-015 and FR-016 make config roots closed-world. Each root is `/etc/<first segment>` of a desired config destination. Every file below it, including dotfiles and nested files, is observed and removed when not desired. Roots are derived from the current desired state only, not from the baseline. When a service is deselected and no destination remains under its root, the root stops being managed and its files stay on disk. A non-UTF-8 file under a root fails observation. Removal deletes files and leaves emptied directories. The spec states all of this (Managed config root derivation, Closed-world config roots, Config deletions are explicit).
Alternative: specify cleanup of retired roots. Rejected because the code does not do it.

### D15. Invariants are fixed markers, not operator declarations
001 FR-010 asks for declared invariants that are verified before apply and after convergence. The loader always sets the markers BoundariesDeclared and DeterministicPlan, and planning rejects a desired state without them. A repository cannot change them, so the check cannot be observed. IdempotentApply is accepted but never checked. The observable checks are the pre-apply validations (dependency cycles, pre-flight targets) and post-apply verification. FR-010 maps to Post-apply verification, with this note. Success with retry is decided by verification alone, so a remaining file diff with active units still counts as converged. The spec therefore does not claim a post-apply re-diff.
Alternative: specify operator-declared invariants. Rejected because a repository cannot declare them.

### D16. Revisions are resolved commits, and rollback still needs Git
007 FR-020b anchors state on the resolved immutable revision. In init'd mode the desired revision is `git rev-parse HEAD` after checkout. Retained snapshots, convergence records and rollback lookup use it. A branch name passed to `--rollback-to` is therefore missing_snapshot. 015 FR-014 says Git reachability must not constrain rollback, and that the scope is `host:<hostname>:<machine-id>`. The code clones the source repository into a temporary directory, fetches and checks out the target revision, and loads desired state from it before it checks eligibility, in both preview and execution. An unreachable commit therefore fails with a git error, and a revision whose layout no longer loads fails with that load error. The scope is `host:<hostname>` without machine-id. The spec follows the code (Revision-anchored reconciliation history, Rollback target must be fetchable from Git, Managed scope identity).
Alternative: follow 015 FR-014. Rejected because tests and code take precedence.

### D17. Performance budgets are not requirements
001 SC-002 (plan under 30 s) is a measurable outcome, not a contract. The tests pin looser budgets: a 50-artifact apply under 120 s and rendering under 1 s (`test_performance.rs`). It is ledgered `process`.
Alternative: specify the 30 s budget. Rejected because no test pins it.

### D18. Tolerated runtime variance is not specified
`diff_normalized_snapshots` records runtime_variance without automatic action when an observed object carries a `runtime_variance=tolerated` material field. Neither the observed snapshot builder nor any other code sets that field, so the case cannot arise from a real host. The spec omits it and states only the recover-derived runtime_variance record. 006 FR-018 maps to Drift action and attention flags with this note.
Alternative: keep the tolerated clause. Rejected because no real input reaches it.

### D19. Config object ids are absolute paths
In real desired and observed snapshots a config file's object id is its absolute path (for example `/etc/app/stale.conf`). The `config:<path>` form appears only in synthetic test snapshots and in a display helper. The spec uses absolute paths throughout (Closed-world config roots, Config deletions are explicit, Stale object deletion).
Alternative: use the `config:<path>` form from the tests. Rejected because plan and apply never emit it for real config files.

### D20. Scope comes from CORE_OPS_HOST or the hostname
The scope helpers check observed host information first, but `read_observed_state` never fills it in. The effective order is therefore the non-empty `CORE_OPS_HOST` value (which `--host` sets for plan, apply, agent and explain), then the system hostname, then `scope:default`. Managed scope identity states that order.
Alternative: list observed host information first, as the code reads. Rejected because it is never populated, so stating it would describe unreachable behavior.

### D21. Out-of-band deletion produces no drift record
When desired equals the baseline and the object is missing from the host, the three-way categorizer matches no case and emits no drift record. The object is still classified create. Three-way drift categories says so (scenario "Out-of-band deletion"); 006 FR-016 expects every drift to be categorized, and this case is not.
Alternative: describe it as external_drift. Rejected because the code does not.

### D22. Plan restart classes ignore runtime state; executable restarts do not
The deterministic plan classifies restart (dependency changed, or referenced config removed) whether or not the consumer's unit is active. The executable plan adds a config-driven restart only for active consumers (D7). For a stopped consumer, plan and apply output can show restart while apply runs none. Both rules are specified as they are (Dependency-driven restart classification, Config change skips inactive consumers).
Alternative: specify that plan and apply agree on restarts. Rejected because they do not for stopped consumers.

### D23. Stale-object ordering is mostly lexical in practice
Observed snapshot dependency references are resolved against the current desired state, so a stale object rarely has edges to other stale objects. Reverse dependency order among deletions then reduces to reverse lexical order of object ids. Stale object deletion states the rule; the scenario uses snapshot inputs, not a repository.
Alternative: specify reverse lexical order. Rejected because the planner does honor edges when the snapshots carry them (rollback previews, retained snapshots).

## Risks / Trade-offs

- [The baseline writes down behavior that 006 called gaps (D1, D2, D3, D9)] → The ledger marks them `unbuilt`, so they stay visible. Closing a gap is a future change with a MODIFIED delta.
- [Overlap with other baselines] → Resolved in the cross-capability review. Reconciliation now owns the agent run lock (`Agent run lock`, `Agent run lock release`, moved from host-agent), rollback preconditions (absorbing controller-state's stateless rejection), `Runtime recovery starts`, `Pre-flight target validation`, `Fail-fast execution`, `Daemon reload control` and `Supported mutation actions` (absorbing the quadlet-artifacts duplicates). The generic add/change/remove step sequence moved to quadlet-artifacts' `Unit lifecycle on create/change/removal`, and the Detached transition after rollback moved to controller-state's `Rollback Enters Detached State`. Enable and disable steps are rejected at planning, so the executor's no-op handling of them is not specified.

## Constitution Check

- 10 Tests Define the Contract: this baseline only documents existing behavior, and every requirement cites tests or code in the ledger. VM-scenario exemption: no host-visible behavior changes. The existing `accepted-config-change-restart` scenario already covers the config-restart path.
- 13 Release Governance and Intent: the proposal declares `- Intent: none`. The change is documentation only and ships no artifact changes.
