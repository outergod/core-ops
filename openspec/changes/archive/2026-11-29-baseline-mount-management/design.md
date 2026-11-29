# Design

## Context

See proposal.md for motivation. This baseline was derived from the frozen Spec Kit features `specs/005-native-mount-management/` (`spec.md` including the `[X-CoreOps]` schema, `contracts/mount-declaration.md`, `contracts/mount-removal.md`, `data-model.md`, `research.md`, `quickstart.md`) and `specs/001-gitops-quadlet-controller/` (`spec.md`, `data-model.md`), and verified against:

- Code: `src/core/evaluate.rs` (mount declaration parsing, `[X-CoreOps]` validation, reference detection, dependency injection), `src/core/unit.rs` (`apply_service_mount_dependencies`), `src/core/types.rs` (unit-name escaping), `src/core/validation.rs` (`validate_mount_model`, `validate_workloads`), `src/core/planner.rs` (`PreparePath`, automount activation, removal ordering), `src/io/apply.rs` (mountpoint preparation, busy-removal check), `src/io/observed.rs` (`read_native_mount_units`), `src/io/repo.rs` (`workloads_from_evaluation`, `NATIVE_UNIT_MANAGED_MARKER`), `src/core/verify.rs` (mount and automount verification), `src/core/reconcile.rs` (run summaries, recovery actions), `src/cli/diagnostics.rs` (`mount_help`).
- Tests: `tests/integration/test_mount_contracts.rs`, `test_mount_reconcile.rs`, `test_mount_failures.rs`, `test_mount_removal.rs`, `test_mount_reuse.rs`, `test_repo_load.rs`, `test_config_cleanup.rs`, `tests/unit/test_validation.rs`, `test_verification.rs`, `test_planner.rs`, `test_types.rs`, `test_evaluation_determinism.rs`, and fixtures under `tests/fixtures/mount_management/`.

Precedence: tests > code > later Spec Kit feature > earlier feature > docs. Where the 005 text and the code disagree, the spec follows the code.

**Goals:** describe today's observable managed-mount behavior: declaration, metadata, validation, consumer wiring, preparation, verification, removal and mount-specific outcomes.

**Non-Goals:** general artifact placement and per-kind lifecycle (`quadlet-artifacts`); repository layout and drop-in discovery (`source-layout`); generic ordering, recovery and idempotence (`reconciliation`); plan/explain/status rendering (`operator-output`); audit records (`host-agent`).

## Decisions

### D1. A `.mount` is "managed" only when it has an `[X-CoreOps]` section
- Spec now: `Managed mount declaration` and `Mount artifacts without X-CoreOps`.
- Alternative: 005 FR-001 treats every user-authored native mount as a first-class managed artifact, and `[X-CoreOps]` as optional metadata (`CreateMountpoint` is optional with default true).
- Why: `ParsedManagedMount::from_mount_artifact` returns no declaration without the section. Such a unit is still written and started, but `verify_workload` then fails it with `mount declaration missing`, so in practice the section, even empty, is required for a mount to converge. The spec states both halves instead of the FR's intent.

### D2. Service-to-mount references come from native directives, not a declared list
- Spec now: `Service mount references`: a service references a mount through `RequiresMountsFor=`, `After=` or `Requires=` in its base `.container`/`.pod` artifacts; `Consumer dependency directives` then appends a normalized block to every container and pod artifact of that service.
- Alternative: FR-003/FR-006 and the contract describe services "declaring" mount references that the controller then "materializes"; `data-model.md` has a `MountDependency` with explicit `mount_ids`.
- Why: there is no separate declaration surface (`service.yaml` has only `config-root`). The operator writes at least one native directive and core-ops completes it. The injected `RequiresMountsFor=` is placed under a `[Service]` header (see Risks).

### D3. References to undeclared mounts are silently ignored
- Spec now: the `Unknown unit name is not a reference` scenario: `Requires=missing.mount` with no managed mount produces no dependency and no error.
- Alternative: FR-016 and the contract require rejecting a reference to a mount stem not declared by a selected service.
- Why: reference detection only matches declared mounts, so the `MissingMountReference` check in `validate_mount_model` (pinned by `tests/unit/test_validation.rs::rejects_mount_dependency_for_unknown_mount_reference`) cannot fire from a real source repository. FR-016 is recorded as unbuilt in the ledger.

### D4. `[X-CoreOps]` drift is full-content drift
- Spec now: `Deployed mount units retain X-CoreOps`: contents are written verbatim and compared in full.
- Alternative: FR-013b forbids reporting drift when only `[X-CoreOps]` differs (unless semantics change).
- Why: `diff_workloads` compares whole workloads. FR-013b is unbuilt; the spec records the actual comparison.

### D5. The `[X-CoreOps]` schema is narrower than the code's reader
- Spec now: `X-CoreOps metadata fields`: only `CreateMountpoint` on `.mount`, nothing on `.automount`; network-backed status comes only from `Type=` (`Network-backed classification`).
- Alternative: the parser also reads an `[X-CoreOps]` `NetworkBacked` key.
- Why: `validate_x_coreops_keys` rejects every key except `CreateMountpoint` before `NetworkBacked` could be read, so it is unreachable. The spec follows the observable result, which matches the 005 schema.

### D6. Duplicate and conflicting mounts are caught as duplicate unit names
- Spec now: source-layout `Unit names are unique across selected services`, scenario "Two services claim one mount" (`duplicate unit name: <unit>` at planning).
- Alternative: FR-007 and the contract describe distinct `duplicate mount declaration id` / `duplicate mount target path` errors.
- Why: unit name, identity and target path are all derived from `Where=`, so two services providing the same target necessarily provide the same file name. Evaluation keeps one declaration and the duplicate surfaces in `validate_workloads`. The dedicated mount-level duplicate errors exist in `validate_mount_model` but cannot be reached from a source repository. No dedicated test covers it. A scratch run with two services that both provide `srv-media.mount` confirmed the `duplicate unit name: srv-media.mount` failure, and another with a relative `Where=` confirmed `invalid mount target path`.

### D7. Removal stops every desired container and pod, after stopping the mount
- Spec now: `Managed mount removal`: the plan stops, deletes and reloads (automount before mount); before deleting either file, apply stops all `.container` and `.pod` services in desired state and refuses with `busy mount removal: <Where>` while `Where=` is still mounted.
- Alternative: FR-014 and `contracts/mount-removal.md` require stopping only the dependent services, and doing so first.
- Why: `stop_managed_service_workloads` does not filter by dependency, and the mount's own `StopUnit` action runs before the `RemoveQuadlet` step that stops services. Those services are not restarted in the same run (see Risks).

### D8. Lifecycle states are verification strings, not a state model
- Spec now: `Mount verification`, `Automount verification`, `Mount-aware run summaries`. Outcomes are per-artifact `blocked: …` and `degraded: …` verification details. The only mount-specific run summary that can be observed is the plan's `planned mount-backed changes`.
- Alternative: FR-008 and `data-model.md` define `MountReconciliationResult` with activation, verification and removal statuses and a `DependentServiceEffect`. An earlier draft of this baseline also claimed apply summaries `converged mount-backed services`, `mount blocked`, `mount degraded` and `mount verification failed`.
- Why: those types exist but nothing produces them. The single-pass apply in the library does compute the mount summaries (pinned by `tests/integration/test_mount_failures.rs`). However, every CLI `apply` and `agent` run goes through the retry wrapper, which overwrites the summary with the convergence label (`converged`, `verification failed`, `blocked prerequisites`, …). A scratch run of the CLI path with a managed automount confirmed `converged`. FR-017 and SC-004 ask diagnostics to name affected dependent services, and no output does.

### D9. "Prevent future starts until the mount recovers" is left to systemd
- Spec now: `Running consumers are left running on mount failure` (no stop or restart planned for consumers). The spec says nothing about core-ops blocking later starts.
- Alternative: FR-008 says future starts or restarts MUST be prevented until the mount recovers.
- Why: core-ops has no such gate. Apply's runtime recovery start starts the failed mount unit itself (and any failed consumer), but never stops or restarts a running consumer; and the injected `Requires=`/`After=` make systemd refuse to start a consumer whose mount fails. That is systemd behavior, not core-ops behavior.

### D10. Mountpoint preparation is broader in timing, narrower in scope
- Spec now: `Mountpoint preparation` (at the start of any apply with actions, `Where=` and its parents are created for every `CreateMountpoint=true` mount whose unit file is not yet on the host; directories and symlinks to directories are accepted) and `Mountpoint preparation failures`.
- Alternative: FR-009 allows creating "the declared target path and necessary parent directories" before activation. `data-model.md` adds ownership and mode fields. An earlier draft of this baseline keyed preparation on a `PreparePath` line in the plan output.
- Why: apply prepares every declared mount before executing any action, not only those with a `PreparePath` step. It skips preparation when the unit file already exists, and it checks `CreateMountpoint=false` mounts on every apply with actions. The `PreparePath: <path>` text comes from a report formatter that the CLI does not use, so the spec does not claim it. No ownership or mode handling exists, which matches the fields the 005 schema disallows.

### D11. Host override boundary is enforced through name/`Where=` alignment
- Spec now: `Host overrides of managed mounts` and `Mount unit name matches Where`: a host drop-in that moves `Where=` fails with the name-mismatch error.
- Alternative: FR-013c describes a dedicated "host override must not change Where" rule.
- Why: the same alignment check applies to base and layered units alike. `tests/integration/test_mount_reuse.rs` pins it.

### D12. Automount-backed mounts are started directly on first apply
- Spec now: `Automount activation` limits the "automount, not mount" rule to plan steps for create and change, and states that a runtime recovery start (reconciliation `Runtime recovery starts`) starts the `.mount` directly when it failed verification before apply.
- Alternative: an earlier draft of this baseline said the `.mount` unit is never started directly. `tests/integration/test_mount_reconcile.rs::apply_starts_automount_before_service_without_starting_mount_unit` pins that, but it feeds a hand-built plan to the executor and bypasses recovery.
- Why: on the apply that adds an automount-backed mount, neither unit is observed yet, so the mount fails with `blocked: automount unit not found` and recovery adds a start for it. A scratch run of the real apply path logged `start <automount>`, `start immich.service`, `start <mount>` in that order.

## Risks / Trade-offs

- [Injected `RequiresMountsFor=` sits under `[Service]`] → systemd treats `RequiresMountsFor=` as a `[Unit]` option, so the injected line is likely ignored and path ordering then depends on the operator's own `[Unit]` directives plus the injected `After=`/`Requires=`. Recorded, not fixed.
- [Removal stops unrelated services] → every desired container and pod is stopped during any mount removal and stays stopped until a later reconcile attempt's recovery starts it, which may be a retry within the same apply. Recorded, not fixed.
- [Automount removal may report busy] → the automount's removal step checks `Where=` before the `.mount` unit's own stop action has run, so a currently mounted automount-backed mount can fail as busy. Inferred from action ordering; no test covers it.
- [Plain `.mount` never converges] → see D1. Each apply's recovery re-issues `systemctl start` for it, and a scratch run ended with `repeated failure detected`. Once it is dropped from desired state it is no longer observed, so it is never removed.
- [Mount-specific apply summaries are dead output] → see D8. Tests pin summaries that no CLI path shows.

## Constitution Check

- 10 Tests Define the Contract: the baseline documents existing behavior and cites the tests that pin it. VM-scenario exemption: no host-visible behavior changes, because this change edits documentation only.
- 13 Release Governance and Intent: `Intent: none`, because nothing releasable changes.
