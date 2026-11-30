# Design

## Context

See proposal.md (Why). Current state:

- **Kinds**: `QuadletType` has no service variant. `parse_quadlet_name` (`src/io/quadlet.rs`) maps extensions to kinds for both the loader and the Quadlet directory reader, and `.service` is an unsupported extension. `PayloadKind::Systemd::accepts` (`src/io/repo.rs`) lists the native kinds, and `validate_template_name` limits template stems.
- **Runtime names**: `systemd_unit_for_quadlet_file` already maps `x.service` to itself, `is_template_unit_file` already recognizes `x@.service`, and the runtime unit conflict check therefore already catches `app.service` next to `app.container`.
- **Native unit handling**: the marker is injected for socket, timer, target and path (`workload_from_artifact`). `read_native_passive_units` (`src/io/observed.rs`) observes timer, target and path files that are desired or marked. `target_dir_for_workload` and `target_dir_for_name` (`src/io/apply.rs`) send those kinds to the systemd unit directory. Removal deletes every file named `<target>` or starting with `<target>.` in the target directory.
- **Quadlet directory**: `read_quadlet_dir` treats every file with a known extension under `/etc/containers/systemd` as a managed workload.
- **Container-keyed rules**: socket pairing (`desired_container_stems`, `should_start_service_for_socket`, `should_restart_service_for_container`, the `manage_unit` exemption and the moved starts in `socket_restart_sequence`), on-demand recognition (`on_demand_units`, `on_demand_objects`), marker validation (`validate_activation_marker`), and the ordering ranks all match `QuadletType::Container` only.
- **Generic paths that already fit**: verification of active units and socket-activated services, runtime recovery, on-demand health, enablement (`is_installable_unit` keys on `is_native_unit_type`), dependency references (matched by file name, which for a native service is also its runtime name), and the `service/<name>` label in operator output.

## Goals / Non-Goals

**Goals:**
- A native service behaves like a container wherever the specs say "container", except that it is written verbatim to the systemd unit directory and needs no generator.
- No unmanaged `.service` file in either directory is ever observed or removed.

**Non-Goals:**
- **Mount dependencies from `service.yaml`.** They keep editing only containers and pods. Native services declare `RequiresMountsFor=` themselves.
- **Reserved names.** A source repository can still declare `core-ops.service` or `core-ops.timer` and overwrite the agent's units, as it already can for the timer.
- **New drop-in semantics.** `systemd/<unit>.service.d/` drop-ins merge into the base unit like for every non-socket unit.

## Decisions

### D1. A `QuadletType::Service` variant, accepted only under `systemd/`
`parse_quadlet_name` maps `.service` to `QuadletType::Service`, `PayloadKind::Systemd` accepts it, and `validate_template_name` allows `@` stems for it (instance files such as `backup@daily.service` are allowed, like for other native kinds). `is_native_unit_type` includes it, which makes enablement apply with no further change.
- *Alternative*: reuse `QuadletType::Container` with a flag. Rejected because placement, marker, observation and generator semantics differ, and every exhaustive match over the type should be forced to decide.

### D2. The Quadlet directory reader skips `.service`
`read_quadlet_dir` ignores files that parse as `QuadletType::Service`, logging them like unsupported extensions. Native services live only in the systemd unit directory.
- *Why*: the reader is closed-world. Without the skip, a stray `.service` in `/etc/containers/systemd` would become a managed workload and be planned for removal.

### D3. Marker, observation and placement like timers
`workload_from_artifact` injects the marker. `read_native_passive_units` also reads `.service` files, under the same desired-or-marked rule, and the two `target_dir_for_*` functions route `service` to the systemd unit directory. The marker is what keeps the many unmanaged services in `/etc/systemd/system` out of observation.

### D4. Removal deletes exactly the unit file in the systemd unit directory
For targets in the systemd unit directory, `RemoveQuadlet` deletes `<target>` only, not every file starting with `<target>.`.
- *Why*: operators commonly keep drop-ins in `<unit>.service.d/` next to a managed service. The prefix match would call `remove_file` on that directory, which fails and aborts apply. The same hazard exists today for `<unit>.timer.d/`. The Quadlet directory keeps its current matching.

### D5. "Service-like" units: containers and native services
A helper `is_service_like(&QuadletType)` (container or native service) replaces the container checks in socket pairing, on-demand recognition, marker validation and the socket service pass. The stem-to-service mapping is unchanged: `<stem>.service` is the runtime unit for both. For a native service, `<stem>.service` is the unit itself, so the existing "restart `<stem>.service` once" rule restarts it, and its own diff gets no start or restart.
- *Alternative*: duplicate each container rule for services. Rejected because the rules must stay identical (proposal: activated like a container).
- The requirement title "Socket-activated containers" stays, because titles are stable identifiers. Its text now names native services too.

### D6. Ordering ranks
Native services rank right after containers on add and change (so a timer or socket that names one comes later), and right before containers on removal.

### D7. Marker validation message
`Activation=` in a unit other than a container or native service fails with `X-CoreOps Activation is supported only in .container and .service units: <unit>`. The old message named only containers and would be wrong.

## Risks / Trade-offs

- [An existing unmanaged `/etc/systemd/system/<name>.service` with the same name as a newly desired native service is overwritten] → Same behavior as for timers today. The plan shows it as a create, so the operator sees it before apply.
- [A native service named like core-ops' own units replaces the agent] → Out of scope (Non-Goals). Recorded for a follow-up if it matters.
- [The persisted snapshot gains the material type `service`] → Rollback to 4.0.0 fails to load such a source repository (`systemd payload kind cannot accept file`), so rolling back requires removing native services from the source first.

## Migration Plan

None needed. Existing repositories have no `.service` files under `systemd/`, because the loader rejected them.

## Constitution Check

- **2 Declarative state is truth**: native services are reconciled from the source like every other kind, and removal leaves only operator-owned drop-ins behind.
- **3 Simplicity**: one new kind that reuses the container rules through one helper, rather than parallel rules.
- **6 Open standards**: plain systemd service units, no core-ops-specific format beyond the existing `[X-CoreOps]` marker.
- **8 Safe defaults**: unmarked services in either directory are never observed or removed. On-demand services are never started.
- **9 Conservative public evolution**: a new accepted file kind and a reworded validation message. Nothing is removed, so the intent is minor.
- **10 Tests define the contract**: loader, planner, verification and stub tests per rule, plus an accepted VM scenario (task 6.1).
