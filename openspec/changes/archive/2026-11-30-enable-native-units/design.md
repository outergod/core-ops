# Design

## Context

See proposal.md (Why). Current state:

- **Plan actions**: `PlanActionType::EnableUnit` and `DisableUnit` exist, but `enforce_plan_boundaries` (`src/core/boundaries.rs`) rejects them. `apply` treats both as no-ops (`src/io/apply.rs`, commented "Quadlet-generated units rely on [Install] processing"), and `remaining_step_counts` skips them.
- **Apply phases**: phase 1 runs prepare, write, remove, stop and reload in plan order. Phase 2 runs the deferred starts and restarts. `--no-reload` suppresses `ReloadSystemd`.
- **Observation**: `query_unit_state` already reads `UnitFileState`, but `map_enabled_state` collapses every value except `enabled` into `Disabled`, which loses `masked`. Every desired unit's runtime name is queried, and native units' runtime names equal their file names.
- **Desired snapshot**: `Workload.enabled_state` is always `Enabled` on both the desired and the observed side, and it feeds the `enabled_state` material field. It never differs, so it does not reflect real enablement.
- **Verification and recovery**: `verify_workload` judges activity only. `augment_plan_with_recovery_actions` adds `StartUnit` for every failing, recoverable target.
- **Templates**: the activation guard drops start, stop and restart of template units. Template units cannot be enabled without an instance name.

## Goals / Non-Goals

**Goals:**
- After an apply, every installable native unit is enabled exactly as its current `[Install]` says, with no stale links from earlier contents.
- Enablement is reconciled like activity: drift is detected, planned as `recover`, and fixed by apply and agent.

**Non-Goals:**
- **Quadlet `[Install]`.** Podman's generator turns it into generator-directory links at boot, so `systemctl enable` on a generated unit fails ("generated" units).
- **Template enablement** (`DefaultInstance=`, `enable backup@daily.timer`). Instances are not managed objects.
- **Tracking enablement in the file snapshot.** Enablement is runtime state, so it is verified and recovered like `ActiveState`, not diffed as file content.
- **Honoring units the operator linked by hand** beyond `[Install]`. `reenable` replaces them, because a managed unit's links follow its file.

## Decisions

### D1. "Installable" is decided from the file, not from systemd
The unit counts as installable when its `[Install]` assigns a non-empty `WantedBy=`, `RequiredBy=`, `UpheldBy=` or `Alias=`. The section is parsed with the same tolerance as the socket and timer parsers (whitespace around `=`, comments skipped). A pure function in `src/core/unit.rs` decides it from the unit name, type and contents.
- *Why not `UnitFileState`.* systemd reports `static` for units without install info, but only after the unit is loaded, so a plan for a unit that has not been written yet could not use it. Deciding from desired contents keeps planning pure and lets plan know the step before apply.
- `Also=` alone does not count: enabling such a unit only enables the others, which are managed and decided on their own.

### D2. `reenable` on create and change, `disable` on removal or loss of `[Install]`
`actions_for_diff` emits `EnableUnit` after `ReloadSystemd` for a created or changed installable unit. It emits `DisableUnit` after `ReloadSystemd` for a changed native unit that is no longer installable, and between `StopUnit` and `RemoveQuadlet` for a removed native unit. Apply runs `EnableUnit` as `systemctl reenable` and `DisableUnit` as `systemctl disable`, both in phase 1 in plan order, so links exist before phase 2 starts anything.
- *Why `reenable`.* It is `disable` plus `enable`, so it removes the links of the old `[Install]` before creating the new ones. It is idempotent and works for a unit that was never enabled. One action type covers create, change and recovery.
- *Why disable before the delete.* `systemctl disable` locates links by unit name, and it can still resolve them while the file exists. Afterwards the dangling links would survive.
- *Removal disables every native unit*, installable or not. Disabling a unit without links is a no-op, and the observed file may carry an `[Install]` the desired state never saw.
- *Alternative*: `enable --now`. Rejected because starting stays with the existing lifecycle and the on-demand and socket rules.
- *Alternative*: compare old and new `[Install]` and skip `reenable` when unchanged. Rejected because it adds a code path to save one idempotent call per changed file.

### D3. Raw `UnitFileState` on `ObservedUnit`
`ObservedUnit` gains `unit_file_state: Option<String>`, the same way 3.3.0 added `load_state` and `result`. `enabled_state` stays for existing consumers.
- *Alternative*: add `Masked` and other variants to `EnabledState`. Rejected because the enum is shared with `Workload` and the snapshot, whose `enabled_state` field would then start to differ (see Context).

### D4. Verification and recovery
For installable units, `verify_workload` checks for a mask before the activity checks, because the mask is why such a unit is inactive, and checks for enablement after them, so an inactive unit that is not masked reports its activity failure first. Recovery reads observed state directly rather than parsing the verification detail. For each installable unit that is neither `enabled` nor `masked` and has no enable or disable step in the plan, it adds `EnableUnit` (precondition `runtime reconciliation required`). The existing `StartUnit` recovery is unchanged, except that it skips masked units and units that fail only their enablement check, which are active.
- The deterministic plan needs no change: a verification failure already becomes `recover` with the failure detail as cause. A disabled but active timer surfaces as `recover` with `unit not enabled: disabled`.
- *Masked units* are neither enabled (that fails: "Unit file is masked") nor started (that fails the same way and would abort apply). An operator who masked a unit gets a report, not a fight.

### D5. `--no-reload`
`systemctl enable` and `disable` reload the daemon themselves unless given `--no-reload`. With `apply --no-reload`, apply passes it through, so the flag keeps its meaning of "core-ops triggers no daemon reload".

### D6. Templates and the guard
The template activation guard also drops `EnableUnit` and `DisableUnit` for template units. That is unreachable from `actions_for_diff`, because templates are never installable, but it keeps the guard complete if another rule ever emits these actions.

## Risks / Trade-offs

- [The first apply after the upgrade enables units an operator deliberately left disabled] → The proposal calls this out. Such an operator should remove the `[Install]` targets in the source. Masking is not an option for a unit core-ops writes to `/etc/systemd/system`: a plain `systemctl mask` fails because the file exists, and a `--runtime` mask in `/run` is shadowed by it (both checked on a VM).
- [`reenable` drops links that an operator added by hand to a managed unit] → Accepted (see Non-Goals). The unit's file is the declaration.
- [An `[Install]` that names a target which does not exist] → `systemctl enable` still creates the link and exits 0, the same as by hand.
- [A mount with both an automount and `WantedBy=`] → Enabling mounts it at boot, which bypasses the automount. That follows the user's own `[Install]`, and core-ops does not second-guess it.

## Migration Plan

No source change is needed. On the first apply after the upgrade, every installable native unit that is not `enabled` is planned as `recover` and enabled. On `matrix` that means `traefik.socket` and `http.socket`. Rollback to 3.3.0 leaves the links in place, and 3.3.0 ignores them.

## Constitution Check

- **2 Declarative state is truth**: enablement follows the unit's own `[Install]` and is re-established when it drifts.
- **4 Explicit effects and failure**: enable and disable are explicit plan steps, and masked units are reported instead of being forced.
- **5 Idempotence and convergence**: `reenable` is idempotent, and an enabled installable unit verifies with no further steps.
- **8 Safe defaults**: enabling never starts a unit. Masks are never removed.
- **9 Conservative public evolution**: removing "No unit enable or disable" removes a contract operators could rely on: core-ops now enables units on upgrade and overrides a manual disable. No CLI, file format or schema changes, but by the release policy a removed contract is major. The proposal explains the upgrade effect, and removing `[Install]` targets is the opt-out.
- **10 Tests define the contract**: unit and stub tests per rule, plus an accepted VM scenario with a reboot (task 5.2).
