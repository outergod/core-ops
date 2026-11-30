# Follow-Ups

Deferred implementation work and discoveries that should be revisited after the active spec work is complete.

## CLI UX

### Init Command

> Historical note: the `init`-as-explicit-entry-point + remove-`repo`/`rev`
> redesign described here shipped in spec/015. Stateless `--source-repo`
> for plan/apply/explain shipped in spec/017. The remaining open items
> in this section are about argument persistence and recovery UX,
> below.

Other arguments currently taken by `plan`, `apply`, and `agent` which should persist are `quadlet-dir`, `systemd-unit-dir`, `state-file`, and `audit-dir`.

`rollback-plan-only` (apply option) is completely misplaced and should instead become the `rollback` option for `plan`.

There should be an explicit flow to re-initialize using `init`, e.g. using `--reinitialize` that changes the tracking repo and/or ref.

### Reconciliation Cleanup

Investigate the contents of status.json and deterministic-state.json to see whether state is duplicated. Consider removing state from status.json if duplicated.

### Help Text Fidelity

The current `help` command output is all over the place. Help output should encode *mental model*, not mere syntax.

```
GitOps controller for Quadlet, native systemd units, and mount-aware reconciliation

Usage: core-ops <COMMAND>

Commands:
  plan     Compute a reconciliation plan, including native .mount/.automount artifacts with minimal [X-CoreOps] metadata and generated dependency semantics
  apply    Apply a reconciliation plan, including CreateMountpoint-driven mountpoint preparation and mount-aware native unit activation
  agent    Run the agent once (intended for systemd service execution)
  status   Display canonical persisted provenance from a status snapshot, treating invalid or missing snapshots as absent
  explain  Explain a single managed object using the authoritative reconciliation model
  help     Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version

License:
  GNU Affero General Public License version 3 or later (AGPLv3+)
```

- Summary at the top should be aligned with README: `Convergence engine for systemd-based hosts`
- `plan` and `apply` should be changed to `Compute desired vs actual state diff` and `Converge system to desired state`, respectively
- `status` shorten to `Display canonical persisted provenance`
- `explain` shorten to `Explain a managed object`
- Additional information that's otherwise lost should instead go into individual command `help` descriptions, e.g. `core-ops help plan` can explain details about mount artifacts, X-CoreOps metadata etc.

### Status Command Output

The output provided by `status` is currently machine-readable by default and there is no human-readable alternative. There should be an option to change the output type aligned with the other commands, and it should be humane by default.
In addition, the help for the `state-file` option is far too verbose.

### Non-root behavior

`core-ops` happily runs when using with an underprivileged user and will provide false or misleading information. For instance,
```
core-ops status
provenance
{
  "status": "absent"
}
```

Instead of a warning that the user doesn't have permission to read or operate on the status file.
`core-ops` should ideally check either:
1. Whether the running user has all necessary permissions to operate or at least
2. Just flat-out deny not running as non-root

For now, go with option 2.

## NFS-backed library mounts in real workloads

Real homelab workloads (Immich photo library, Nextcloud data
directory, etc.) frequently back container volumes with NFS mounts
declared in `services/<svc>/systemd/*.mount` units. Spec/017's
`examples/03-immich/` uses a Podman-managed `*.volume` instead because
NFS mount declarations are orthogonal to the validation iteration's
scope. A future iteration could ship a worked example exercising
mount-aware reconciliation against an NFS source. (Spec/017 synthesis
table classification: C.)

## Source Repository UX

> The `Source repository` vs `workload Git repository` naming gap and the
> remaining authoring-tool follow-ups below. Spec/016 + spec/017 closed
> the "rich, documented real-life examples" and "QnA for known
> limitations" bullets — see `examples/<NN-slug>/` and the synthesis
> table at `specs/017-real-world-validation/spec.md`.

There should ideally be:
- User facing documentation how to author valid source repositories
- Agentic documentation for the same
- An installable Agent skill that teaches agents how to deal with source repositories
- A core-ops command that creates a source repository with basic layout, README.md and AGENTS.md from scratch (maybe plus the skill)

These changes should be structured around schema, patterns (conventions), and tooling.

## Installation UX

For better integration and install experience, provide:
- An RPM that also includes the systemd unit/timer
- An RPM repository that can easily (-> documentation) be added to install the artifacts from
- A warning why there is no `curl ... | sudo bash` convenience script (nobody should ever use that -> threat model)

## README asciinema

To give potential users an idea of what it's like to run `core-ops`, embed an asciinema that shows running `apply` on the front page of the project.

## Secrets UX

Integrate with `core-ops` one or more mechanisms including `podman secrets` and/or `systemd-credstore` to manage secrets. `core-ops` doesn't have to replace the mechanisms, but at least be aware of them when Quadlets reference secrets this way and be able to check for them and bail out with a meaningful error if they don't exist, and explain how to create them. Optionally, integrate secrets creation wrapping the two tools with `core-ops`.

Levels of integration:
1. Detection only
  - validate existence
  - fail clearly
2. Reference awareness
  - understand how Quadlets refer to secrets
3. Provisioning (optional)
  - create via wrapper

## Capability Baseline Findings

> Found while building the OpenSpec capability baseline (2026-11-29). The
> baseline specifies today's behavior, defects included; fixing one is a
> normal OpenSpec change that MODIFIES the affected requirement. References
> such as "controller-state decision 22" or "source-layout D19" point to the
> `design.md` of the archived `baseline-<capability>` change. Spec Kit IDs
> resolve through `specs/LEDGER.md`.

### Unbuilt Spec Kit requirements

- 005 FR-013b: no drift exemption for `X-CoreOps`-only differences in mount
  units; the diff compares whole contents.
- 005 FR-016: references to undeclared `.mount` units are silently ignored
  instead of rejected.
- 006 FR-003: no formatting normalization, so formatting-only edits count as
  updates (reconciliation D2).
- 006 FR-005: action classes come from desired vs observed only; the
  last-applied baseline only affects drift reporting (reconciliation D1).
- 006 FR-014: `replace` is never classified, and nothing reports removed or
  recreated objects or the expected disruption (reconciliation D3).
- 007 FR-026: nothing produces `converged_with_tolerated_variance`; the
  result view is built but never printed (operator-output D7).

### Defect candidates

Crashes and broken guarantees:

- Field-diff truncation slices at byte 120 (`&single_line[..120]`) and
  panics on a multi-byte UTF-8 boundary in human plan/apply output.
- A hard error after the in-progress write (e.g. a failing `systemctl`
  call) leaves `status.json` at `in_progress`; `status` reports Reconciling
  until the next attempt (controller-state decision 22).
- Rollback overwrites `desired_state.requested_ref` with the target SHA,
  which breaks re-attach (015 FR-006/SC-004).
  `rollback_from_converged_sets_detached_flag` returns early and never
  asserts (controller-state decision 8).
- Published `SHA256SUMS` lines carry a `dist/` prefix, so `sha256sum -c`
  fails on a flat download (distribution D9).

Correctness:

- A drop-in under `hosts/<h>/A/` that targets service B's unit is applied
  to B; a base drop-in in service A that targets B's unit passes validation
  but is silently not applied (source-layout D19).
- Same-named host overlay drop-ins from two overlay directories targeting
  one unit are ordered by directory enumeration, not deterministically.
- Plan classifies a restart for a stopped consumer, but apply executes none
  (reconciliation D22). Relatedly, an inactive socket-activated consumer
  reports `restarted` without a restart (operator-output D17; contradicts
  014 FR-005/SC-003).
- A socket drop-in removed from desired state is never observed or removed
  (socket-restart-sequence D7: needs a drop-in ownership model).
- Socket restart activation race: a connection re-activates the service
  between the phase-1 stop and the phase-2 socket restart, or the service is
  `activating`/`deactivating`/`reloading` at observation, so systemd refuses
  the socket restart; a re-run sees no socket diff and does not retry it.
  Fix: an atomic stop-restart-start step (socket-restart-sequence
  follow-up a).
- `Service=` retargeted in the same change: the previously activated service
  keeps the listening descriptors, so the socket may fail to bind until the
  old service is stopped (socket-restart-sequence follow-up b).
- Explain reports `failed` for containers that do not exist yet
  (operator-output D10).
- `init --force` with a different repository or ref resets the state to
  never-run (`write_init_state` → `persist_never_run_state`), dropping the
  last applied revision. The next apply finds managed objects but no last
  applied revision, so `classify_apply_run_display_state` labels it
  `(recovery from failed initial apply)` although the earlier apply
  converged. Seen in every VM scenario that re-inits with `force: true`
  (e.g. `accepted-native-service-units`, apply-v2 and apply-v3).
- `release-metadata.json` hardcodes the gate status `passed`, and the merged
  release download keeps only one architecture's copy (distribution D5).
- The release job treats any `gh release view` error (auth, network) as a
  missing release.
- `create_guest` leaks the static IP lease when Ignition rendering or
  console-log setup fails after allocation.
- The README "Release & Verification Model" paragraph predates the
  release-governance redesign (distribution D15).

Smaller:

- Audit records always write `diffs 0`.
- `escape_json` escapes only backslash, quote and newline; other control
  characters make the audit event invalid JSON.
- Stateless and `--force-no-state` audit events carry null controller
  provenance.
- Suggested checks name a nonexistent `<stem>.service` for config files,
  e.g. `systemctl status Caddyfile.service` (operator-output D22).
- `impacted_objects` lists the failed object's own dependencies, not
  downstream impact (operator-output D9).
- Mount help hints match substrings (`blocked:`, `degraded:`) that never
  appear in error messages, and could attach to non-mount errors.
- The config path traversal check rejects legitimate names containing `..`,
  e.g. `config/a..b` (source-layout D18).
- Layout errors exit 1 in init'd mode but 65 in stateless mode, and init'd
  messages name the temporary clone path (source-layout D17).
- `skill install --global` with an empty or relative `HOME` writes relative
  to the working directory.
- `environment.overrides.image_version` only changes a label; the base image
  comes from `CORE_OPS_VERIFY_BASE_IMAGE`.
- `core-ops-verify validate --spec specs/009-serial-console-readiness/spec.md`
  fails because 009 lists non-enum scenario class names
  (verification-harness D10).

Test hygiene:

- `tests/integration/test_config_roots.rs` and
  `tests/unit/test_socket_dropin_precedence.rs` are not declared in their
  `mod.rs`, so they never compile or run.
- The `detect-config-file-misattribution` step of
  `accepted-socket-activated-trigger.yaml` always passes: it runs
  `! core-ops apply … | grep -F …`, but `core-ops` is not on the guest
  `PATH` (the harness runs it from `/var/tmp/core-ops-verify/<run>/bin/`),
  so the command fails with "not found", `grep` sees no input, and `!`
  turns that into success. The ConfigFile misattribution check has never
  run. Fix: give the harness a "step stdout does not contain" assertion and
  apply that to the apply step's output, or put the binary on the guest
  `PATH`, and make guest checks fail when the command itself fails.
- `tests/integration/test_mount_failures.rs` pins mount apply summaries that
  only the library `reconcile_apply` produces, not the CLI.
- The `core-ops skill` bundle has drifted from loader behavior, and no test
  cross-checks the two (skill-install D5).
- Each baseline `design.md` lists behaviors that rest on code reading only
  (e.g. agent exit codes, timer schedule, OS-hostname host fallback,
  VM-only harness paths); they are candidates for tests.
