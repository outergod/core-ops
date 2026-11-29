# Proposal

## Why

core-ops treats every unit file as a unit it can start, query and verify. A template quadlet such as `services/x/quadlet/site-build@.container` becomes the systemd template `site-build@.service`, which systemd will neither start nor describe without an instance name. `apply` aborts at `StartUnit site-build@.service`. After that, every `plan` fails while querying the template, even once the file is gone from the source repository, until someone deletes it from the host by hand (field report: `docs/brief-on-demand-units.md`, point 1). Template units are the natural shape for per-branch build pipelines, so this blocks deployment.

## What Changes

- A unit file whose stem ends in `@` is a **template**. core-ops writes it and runs `daemon-reload`, and never starts, stops, restarts, queries or verifies the template unit itself. This holds in observation, verification, runtime recovery and planning, whichever rule would otherwise schedule the action.
- A template on the host never makes `plan` fail. A host left broken by the old behavior plans and applies normally again.
- **Running instances** (for example `site-build@main.service`, started by a timer or another unit) are found by pattern (`site-build@*.service`), never by querying the template. They are not managed objects: no plan entries, no verification, no recovery.
- **Template change**, or a change to a config file the template references: by default running instances keep the old definition until their next start, and `plan` lists each of them. A new `--restart-instances` flag on `apply` restarts them after the reload. The same flag on `plan` previews it. `agent` stays off by default and accepts the same flag or `CORE_OPS_RESTART_INSTANCES`, so a drop-in on its service unit can opt in.
- **Template removal**: running instances are stopped, then the file is deleted and systemd reloaded.
- Plan JSON entries for templates gain an optional `instances` list, and human plan output gains one line per instance. Both are additive.
- The source loader accepts template stems for `.container`, `.volume`, `.network` (quadlet) and `.socket`, `.timer`, `.path`, `.target` (systemd). Volume and network templates use Quadlet's names (`cache@.volume` → `cache-volume@.service`); volume template instances are never stopped or restarted, like volumes. Template `.pod` (Quadlet gives all instances one pod name), `.mount` and `.automount` (systemd forbids templates) fail the load, as do `.volume`/`.network`/`.pod` instance files such as `cache@main.volume`, which Quadlet turns into a broken unit.
- Two artifacts with the same runtime unit name (`cache@.volume` and `cache-volume@.container`, or `data.volume` and `data-volume.container`) fail validation. Only the file names were compared before.
- All new load and validation errors reject inputs that never produced a working unit.
- New capability `unit-activation` holds the template rules. It is scoped to own every rule about when core-ops makes units active. Later changes add on-demand activation, `Result=`-based health and enablement of native units with `[Install]`.

## Capabilities

### New Capabilities
- `unit-activation`: decides when core-ops starts, stops or restarts a managed unit and when it leaves activation to something else. Covers units it never starts itself and how their runtime state is found and judged. This change adds the template unit and template instance requirements.

### Modified Capabilities
- `quadlet-artifacts`: templates become a supported unit shape. Runtime naming, the create/change/removal lifecycle and runtime verification exclude the template unit itself.
- `reconciliation`: runtime recovery, dependency-driven restart classification, deferred activation and post-apply verification account for templates and instance targets.
- `operator-output`: the plan JSON entry gains `instances`, human plan output shows instance lines, and apply output attributes instance stops and restarts to the template's entry.
- `source-layout`: which kinds accept a template stem, rejection of Quadlet instance files other than containers, and unique runtime unit names.
- `host-agent`: the agent's opt-in to instance restarts.

## Impact

- Code: `src/core/unit.rs` (template detection), `src/io/observed.rs` (skip template queries, instance discovery), `src/core/planner.rs` (template lifecycle, activation guard, instance actions), `src/core/reconcile.rs` (recovery filter, option plumbing), `src/core/verify.rs` (skip templates), `src/core/types.rs` (observed instances, plan instance notes), `src/cli/report.rs` (JSON/human rendering, apply attribution), `src/io/apply.rs` (instance event attribution), `src/io/repo.rs` (template kind and instance file checks), `src/core/validation.rs` (runtime unit uniqueness), `src/cli/args.rs`, `src/main.rs`, `src/cli/plan.rs`, `src/cli/apply.rs`, `src/cli/agent.rs`.
- CLI: new `--restart-instances` on `plan`, `apply` and `agent`; new `CORE_OPS_RESTART_INSTANCES` for `agent`. No flag or output field is removed or renamed.
- No new dependencies. No persisted state format change.
- Skill: the bundled `core-ops skill` document is copied out of the frozen `specs/016-source-repository-layout/skill/` to `skill/core-ops-source-repo/SKILL.md` (now the embedded, shipped copy), so it can gain the template rules. The frozen original stays unchanged.
- Coordination: the parallel change `socket-restart-sequence` owns "Socket drop-in changes restart the socket", "Socket-activated containers" and "Socket-activated service verification". This change does not modify them. Its template guard filters any socket-originated action that would target a template.

## Release

- Intent: minor
- Note: Support template quadlets and template units (`name@.container`, `.volume`, `.network` and native kinds): core-ops writes and reloads them without starting or querying the template, lists running instances in `plan`, stops them on removal, and restarts them on a template or config change with the new `--restart-instances` flag.
