# Design

## Context

See proposal.md (Why). Current state:

- **Executable plan**: a changed `.network` is a service-like artifact, so `actions_for_diff` writes it, reloads and restarts `<stem>-network.service`. The only dependent-restart pass in `plan()` handles config files (`workloads_referencing_config`).
- **Deterministic plan**: the dependency graph already has `Network=` edges (reconciliation/Dependency graph from unit directives), so "Dependency-driven restart classification" shows network and volume consumers as `restart`. Execution and display disagree for both kinds.
- **Quadlet semantics**: the generated `<stem>-network.service` is a oneshot with `RemainAfterExit=yes` that runs `podman network create --ignore`. Its `ExecStop` removes the network only with `NetworkDeleteOnStop=true`. `podman network rm` fails while any container is attached unless forced. The same `--ignore` applies to volumes (`podman volume create --ignore`).
- **Apply phases**: phase 1 runs writes, removals, stops and reloads in plan order. Phase 2 runs the deferred starts and restarts.

## Goals / Non-Goals

**Goals:**
- After an apply that changes a network's settings, the host network has those settings, and every consumer that was running runs attached to it.
- The plan shows exactly the stops, starts and restarts that apply performs.

**Non-Goals:**
- **Recreating volumes.** It deletes data. Operators recreate volumes deliberately.
- **Removing the podman network when its `.network` artifact is removed.** Unchanged: stop the network service, delete the file. A leftover network is harmless and may still be in use outside core-ops.
- **Networks referenced only by raw podman name** (`Network=mynet` without `.network`). Those are not managed objects.

## Decisions

### D1. Recreate only when the `[Network]` section changes
A pure function extracts the `[Network]` section from the observed and desired contents, drops comment and blank lines and trims whitespace around `=`, keeping order (repeated keys such as `Subnet=` are order-sensitive). If the results differ, the network is recreated. Otherwise the change is a plain rewrite and reload.
- *Why.* Recreating restarts every consumer. Editing a comment or `[Unit] Description=` must not do that.
- *Alternative*: recreate on any content change. Rejected for the disruption.
- *Alternative*: compare `podman network inspect` against the desired settings. Rejected: it needs a mapping of every Quadlet key to inspect output, and a pure comparison of files is enough because core-ops owns the file.

### D2. Recreation sequence
For a recreated network, phase 1 gets, in order: write the file, daemon-reload, stop each active consumer, stop `<stem>-network.service`, `podman network rm <old-name>`. Phase 2 starts `<stem>-network.service` and then each consumer that was active. The old name is taken from the **observed** file (`NetworkName=`, else `systemd-<stem>`), so a rename removes the old network and the start creates the new one.
- Consumers are desired `.container` and `.pod` artifacts with a `Network=` edge to the network. A socket-activated consumer is stopped like any service and left for its socket to start. On-demand consumers are never started (unit-activation rules); they get the new network on their next activation.
- Inactive consumers are not touched.
- *Alternative*: stop consumers, then `systemctl restart <stem>-network.service` with `NetworkDeleteOnStop=` injected. Rejected: it rewrites authored content and only works from the next start of an already-running network service.
- *Alternative*: `podman network rm -f`. Rejected: it stops containers behind systemd's back, including foreign ones.

### D3. Pre-flight against foreign attachments
Before phase 1, apply runs `podman network inspect <old-name>` for each recreated network. Containers attached that are not among the consumers being stopped abort the apply with `blocked: network <name> is in use by <container>` before any write. A missing network (never created) skips the removal.
- *Why before phase 1.* Discovering it at `rm` time would leave consumers stopped.
- The `blocked:` prefix stops retries (reconciliation/Blocked convergence), because retrying cannot help.

### D4. Template instances
Running instances of a consumer template are attached too. With `--restart-instances` they are stopped and started like consumers. Without it, the network is classified `blocked` with cause `network is in use by running instances of <template>; rerun with --restart-instances`, and nothing is recreated.

### D5. Display follows execution
"Dependency-driven restart classification" propagates from a network only when D1 says it is recreated, with reason `restart required because <network> is recreated`. Volumes never propagate. A changed volume's entry instead carries the note `volume settings take effect only when the volume is recreated; core-ops never deletes volumes`.

### D6. New mutation action
`podman network rm <name>` is added to the supported mutation actions and to the boundary check. `podman network inspect` is a read, not a mutation.

## Risks / Trade-offs

- [Recreation restarts all running consumers at once] → That is what the change means, and the plan shows it beforehand. Consumers restart in dependency order.
- [Apply fails between `rm` and the start of the network service] → The next run sees the file unchanged and the network service inactive, so recovery starts it, and the consumers are recovered as inactive desired units.
- [An operator attached a container by hand] → Pre-flight blocks with its name.

## Migration Plan

No source change is needed. The first apply after upgrading changes nothing unless a network's `[Network]` section differs from the host file.

## Constitution Check

- **1 Functional core**: section extraction, the network-name rule and the sequence are pure planner logic. `podman` calls stay in `src/io/apply.rs`.
- **4 Explicit effects and failure**: every stop, removal and start is a plan step, and foreign attachments fail before any mutation.
- **5 Idempotence and convergence**: a second run finds the network matching and plans nothing.
- **6 Open standards**: uses Quadlet's own naming rule and plain `podman network` commands.
- **7 Observability**: the plan names the recreated network and each consumer restart.
- **8 Safe defaults**: no forced removal, no volume recreation, template instances only with the existing opt-in.
- **9 Conservative public evolution**: no CLI or format change. The new mutation action is additive.
