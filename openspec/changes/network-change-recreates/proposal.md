# Proposal

## Why

Changing a `.network` artifact does not change the network on the host. core-ops rewrites the file, reloads systemd and restarts `<stem>-network.service`, but Quadlet creates networks with `podman network create --ignore`, so an existing network keeps its old subnet, gateway, options and name. A changed `NetworkName=` creates a second network while every running container stays attached to the old one. No consumer is restarted, although `plan` classifies them `restart`.

Field report: after a `NetworkName=` change, a reverse proxy started on the new network while its backends kept running on the old one, and the proxy could no longer reach them until each backend happened to restart. The plan had promised those restarts.

## What Changes

- A `.network` whose `[Network]` section changes is **recreated**. Apply stops the active consumers (desired containers and pods that name the network in `Network=`), stops `<stem>-network.service`, removes the old podman network with `podman network rm`, starts the network service, and starts the consumers that were active again.
- A `.network` change outside `[Network]` (for example `[Unit]` or comments) only rewrites the file and reloads systemd. It no longer restarts `<stem>-network.service`, which had no effect on the network.
- Before any mutation, apply refuses to recreate a network that a container outside the plan's consumers is attached to, with `blocked: network <name> is in use by <container>`. Running template instances that use the network are stopped and started only with `--restart-instances`; without it, the network is classified `blocked`.
- Plan output matches execution: active consumers of a recreated network are classified `restart` with the reason `restart required because <network> is recreated`.
- Volumes are never recreated, because that would delete data. A changed `.volume` no longer reclassifies its consumers as `restart` (they were never restarted). Instead its plan entry notes that volume settings take effect only when the volume is recreated by the operator.
- `podman network rm <name>` joins the supported mutation actions.
- Not included: removing the podman network when a `.network` artifact is removed, and recreating volumes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `quadlet-artifacts`: "Unit lifecycle on change" hands `.network` to the new "Network change lifecycle". New requirements "Network recreation", "Recreated network name", "Network recreation pre-flight", "Network recreation with template instances" and "Volume settings note".
- `reconciliation`: new "Network and volume restart propagation" limits dependency-driven restarts to recreated networks and excludes volumes; "Supported mutation actions" adds `podman network rm`.

## Impact

- `src/core/planner.rs`: network recreation sequence in the executable plan, consumer lookup through `Network=` edges, the template-instance and `blocked` cases, and the narrower dependency-driven reclassification.
- `src/core/unit.rs`: pure extraction and normalization of the `[Network]` section and the effective network name (`NetworkName=`, else `systemd-<stem>`).
- `src/core/boundaries.rs` and `src/io/apply.rs`: the new `podman network rm` action and the attached-container pre-flight (`podman network inspect`).
- Plan JSON: new reasons and the volume note. No CLI or file-format change.
- Tests: planner, apply-stub and pre-flight tests, plus an accepted VM scenario.

## Release

- Intent: minor
- Note: Changing a `.network`'s `[Network]` settings now recreates the podman network and restarts its running consumers, as the plan already showed; other `.network` edits only rewrite the file. A changed `.volume` no longer shows its consumers as restarted.
