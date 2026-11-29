# Design

## Context

See proposal.md for motivation. This baseline was derived from the frozen Spec Kit features `specs/001-gitops-quadlet-controller/` (`spec.md`, `contracts/cli.md`, `contracts/repo-structure.md`, `data-model.md`) and `specs/005-native-mount-management/` (`spec.md`, `contracts/mount-declaration.md`, `contracts/mount-removal.md`, `data-model.md`), and verified against:

- Code: `src/core/unit.rs` (runtime unit naming), `src/io/quadlet.rs` (extension parsing, Quadlet-directory scan, ownership marker), `src/io/apply.rs` (placement, write/remove, lifecycle execution, `--no-reload`), `src/io/observed.rs` (observed-state discovery per kind), `src/io/systemd.rs` (`CORE_OPS_SYSTEMD_UNIT_DIR`), `src/core/planner.rs` (`actions_for_diff`), `src/core/boundaries.rs` (allowed plan actions), `src/core/verify.rs` (per-kind verification, socket trigger resolution), `src/io/repo.rs` (`workload_from_artifact`, payload-kind acceptance), `src/cli/args.rs` and `src/main.rs` (`--quadlet-dir`, `--systemd-unit-dir`, `CORE_OPS_QUADLET_DIR`).
- Tests: `tests/integration/test_quadlet_artifacts.rs`, `test_unit_lifecycle.rs`, `test_no_enable_disable.rs`, `test_socket_dropins.rs`, `test_config_cleanup.rs`, `test_ordering.rs`, `test_plan.rs`, `tests/unit/test_types.rs`, `test_validation.rs`, `test_verification.rs`, `test_planner.rs`, and the in-crate tests in `src/core/unit.rs`, `src/io/observed.rs`, `src/io/apply.rs`.

Precedence: tests > code > later Spec Kit feature > earlier feature > docs. Where Spec Kit text and the code disagree, the spec follows the code.

**Goals:** describe which artifact kinds exist, where each lands on the host, and the per-kind lifecycle and verification semantics as implemented today.

**Non-Goals:** the source-repository shape, payload-kind directories and drop-in merging (`source-layout`); mount metadata, preparation, verification and removal (`mount-management`); diff, ordering, recovery, retry and idempotence (`reconciliation`); report rendering and failure-class labels (`operator-output`); status and provenance (`controller-state`); journald audit (`host-agent`).

## Decisions

### D1. The mutation boundary is "supported kinds plus a fixed action set", not "Quadlet only"
- Spec now: `Supported artifact kinds` lists Quadlet inputs, native socket/timer/target/path/mount/automount units, socket drop-ins and config payloads; reconciliation `Supported mutation actions` restricts plans to seven action types and rejects anything else as `unsupported mutation action: <action>`.
- Alternative: 001 "Supported Mutation Boundaries" puts "non-Quadlet systemd service changes" out of scope and FR-008/FR-011 tie the boundary to Quadlet/systemd/container scope; `contracts/repo-structure.md` says unsupported unit types or directives are rejected.
- Why: later features (002, 003, 005, 016) added native units and config payloads, and the code enforces the boundary only on plan action types. Unit contents and directives are not validated, so the spec does not claim directive rejection.

### D2. Enable/disable is excluded for every kind, including native units
- Spec now: `No unit enable or disable`: core-ops never runs `systemctl enable`/`disable`; a plan containing enable/disable actions is rejected by the action boundary.
- Alternative: FR-013 scopes the rule to Quadlet-generated services, and 001 `data-model.md` lists `enable_unit`/`disable_unit` as plan actions.
- Why: `apply` treats enable/disable as no-ops, the planner never emits them, and `enforce_plan_boundaries` would reject them. Native units in `/etc/systemd/system` therefore get no `[Install]` processing (see Risks).

### D3. Quadlet path default, override and missing-directory failure
- Spec now: `Quadlet directory placement` and `Missing Quadlet directory fails`: default `/etc/containers/systemd`, `--quadlet-dir` on plan/apply/explain, `--quadlet-dir`/`CORE_OPS_QUADLET_DIR` for `agent`, and `missing quadlet dir: <path>` when absent.
- Alternative: FR-003 also says rootless/user-scoped paths are supported "if explicitly configured".
- Why: there is no rootless mode in the code; only the directory itself is configurable. The spec says nothing about rootless.

### D4. Unknown extensions: warn only in the Quadlet-directory scan
- Spec now: `Quadlet directory scan ignores unsupported files` logs `unsupported quadlet extension: <ext>` and skips dotfiles silently, when reading observed state.
- Alternative: 001 FR-002A (not in the ledger inventory) says unknown extensions in the source repo are warned and ignored.
- Why: in the source repo, 016 made unsupported files in payload-kind directories a hard error (`source-layout`). The warn-and-ignore behavior survives only in the observed Quadlet-directory scan, which is what this capability specifies.

### D5. The Quadlet directory is fully owned
- Spec now: `Quadlet directory ownership`: every supported file under the Quadlet directory is observed state, so a file no service provides is planned for removal.
- Alternative: no Spec Kit feature states ownership; native units use a marker (`Stale native unit discovery`) so operator files are left alone.
- Why: `read_quadlet_dir` scans the whole directory recursively with no marker check. This is current behavior and an operator-visible risk, so the spec states it.

### D6. Removed socket drop-ins are not cleaned up
- Spec now: `Socket drop-in placement`: drop-in files not in desired state are neither observed nor removed.
- Alternative: 003 FR-006a/FR-011 and the planner (`plan_restarts_socket_when_socket_dropin_removed`) imply that removing a drop-in from the source removes it from the host and restarts the socket.
- Why: observed state only reads drop-ins whose names are in desired state (`tests/integration/test_socket_dropins.rs`), so a removal diff never arises end to end. `Socket drop-in changes restart the socket` still describes what the planner does when such a diff exists.

### D7. Socket-activation semantics come from the code
- Spec now: `Socket-activated containers` (same-stem rule; no direct start or stop for the container's own create/removal; one restart of `<stem>.service` on container change; socket create/change also starts `<stem>.service`) and `Socket-activated service verification` (`Service=` resolution with last-assignment-wins and empty reset).
- Alternative: Spec Kit says nothing about socket activation in 001/005.
- Why: tests in `tests/unit/test_verification.rs` and `tests/integration/test_plan.rs` pin this behavior. Removing a socket-activated container does not stop its service; the spec says so rather than hiding it.

### D8. Volume plan steps never start or stop, but a new volume is started once
- Spec now: `Volume lifecycle` (plan steps for create/change/remove only write/delete and reload) plus reconciliation `Runtime recovery starts`.
- Alternative: an earlier draft of this baseline said volumes are never started or stopped; 001 FR-013 "enforce unit start/stop actions implied by the plan" is generic.
- Why: the planner gives volumes no start step, but `apply` verifies desired state before executing and adds a start for every failed, unscheduled artifact. A new volume has no observed unit yet, so it fails with `volume unit not found` and gets `systemctl start <stem>-volume.service`. This was confirmed with a scratch run of the real apply path (stubbed `systemctl` log). After that, `systemctl show` reports any queried unit, and a volume always verifies.

### D9. Daemon reload runs per reload step and can be skipped
- Spec now: reconciliation `Daemon reload control`: each reload step runs `systemctl daemon-reload`; `--no-reload` on `apply` and `agent` skips it.
- Alternative: FR-013 requires apply to "regenerate systemd units (daemon-reload)" without an opt-out, and says nothing about how often.
- Why: the planner emits one reload per changed artifact and `--no-reload` exists on both commands. The spec states the observable command sequence.

### D10. Two different ownership markers
- Spec now: `Native unit ownership marker` (`# managed-by: core-ops` on socket/timer/target/path). The mount marker `# Managed by CoreOps` and `[X-CoreOps]` detection are specified in `mount-management`.
- Alternative: a single marker for all native kinds.
- Why: the code uses two literals. Authored mount units are written verbatim without either marker and are found by their `[X-CoreOps]` section.

### D11. Contract items that belong elsewhere
- 001 `contracts/cli.md` (`Validate` command, explicit apply acknowledgement, machine-readable output) and `contracts/repo-structure.md` (top-level `quadlets/`) are not artifact-kind behavior. The `quadlets/` layout was replaced by 016 (`source-layout`), and there is no `validate` subcommand or apply acknowledgement in the CLI. They are left to their owning capabilities' ledger rows.

### D12. Runtime recovery starts are referenced where they change per-kind lifecycle
- Spec now: reconciliation `Runtime recovery starts` owns the rule; `Unit lifecycle on create`, `Volume lifecycle` and `Socket-activated containers` describe plan steps and point to it.
- Alternative: leave recovery entirely to `reconciliation` and keep the "not started" statements unqualified.
- Why: the unqualified statements are false for the real `apply`/`agent` path. A scratch run showed a first apply running `systemctl start gamma-volume.service` and a second `systemctl start app.service` for a socket-activated container. The general recovery semantics remain owned by `reconciliation`.

### D13. Stale Quadlet files in subdirectories fail at different points
- Spec now: `Quadlet directory ownership` has two scenarios. A stale container fails while its stop target is resolved, before anything is written. A stale volume (no stop step) fails at the delete step, after earlier writes.
- Alternative: the earlier draft said all such failures happen before anything is written.
- Why: apply resolves only start, restart and stop targets up front. A scratch run confirmed that `alpha.container` was written before `missing workload: old.volume`.

### D14. Removing a socket that left a drop-in directory fails
- Spec now: the `Removed socket with a drop-in directory` scenario under `Unit lifecycle on removal`.
- Alternative: say that removal deletes "every file" with the artifact prefix.
- Why: removal deletes every top-level entry named `<artifact>` or `<artifact>.*`, and that includes the `<socket>.socket.d` directory. Deleting that directory with a file-removal call fails with `Is a directory`. Drop-ins of a removed socket are not in desired state, so they are never observed or deleted first. A scratch run confirmed the failure.

## Risks / Trade-offs

- [Native units are never enabled] → `.socket`/`.timer`/`.path`/`.target` units placed in `/etc/systemd/system` are started but not enabled, so after a reboot they come back only when the agent's next run re-verifies and recovers them. Flagged for a follow-up change; the baseline does not change it.
- [Quadlet directory ownership] → operator-authored files in `/etc/containers/systemd` are removed. Documented so a later change can add marker-based ownership deliberately.
- [Stale socket drop-ins] → removed drop-ins stay on the host. Documented as current behavior.
- [Socket removal blocked by its drop-in directory] → see D14. Apply fails until an operator deletes `<socket>.socket.d/`. Flagged for a follow-up fix.
- [Broad config roots] → a config payload under `/etc/containers/...` makes `/etc/containers` a managed root, so every undesired file below it, including Quadlet files in `/etc/containers/systemd`, would be planned for removal as a config file. This follows from `Config payload placement` and is not specially guarded. It is inferred from the code and not covered by a test.
- [Unit tests not compiled] → `tests/integration/test_config_roots.rs` and `tests/unit/test_socket_dropin_precedence.rs` are not listed in their `mod.rs`, so they never run. They are not cited as evidence.

## Constitution Check

- 10 Tests Define the Contract: the baseline documents existing behavior and cites the tests that pin it. VM-scenario exemption: no host-visible behavior changes, because this change edits documentation only.
- 13 Release Governance and Intent: `Intent: none`, because nothing releasable changes.
