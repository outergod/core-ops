# Tasks

## 1. Pure network logic

- [ ] 1.1 Add pure functions in `src/core/unit.rs` that extract the normalized `[Network]` section (comments and blank lines dropped, whitespace around `=` trimmed, order kept) and the effective network name (`NetworkName=`, else `systemd-<stem>`) (design D1, D2). Verify with unit tests: a comment-only change and a `[Unit]` change compare equal, a `Subnet=` change and reordered repeated `Subnet=` lines compare different, and names resolve for both cases.

## 2. Planning

- [ ] 2.1 In `src/core/planner.rs`, plan a changed `.network` without settings change as write and reload only, and a recreated one with the sequence of quadlet-artifacts "Network recreation": consumer stops, network service stop and `podman network rm <old-name>` in phase 1, then the network service start and the consumer starts in phase 2 (design D2). Verify with `tests/unit/test_planner.rs` cases for every scenario of "Network change lifecycle", "Network recreation" and "Recreated network name", including socket-activated and on-demand consumers that are stopped but not started.
- [ ] 2.2 Classify the network `blocked` when running instances of a consumer template exist and `--restart-instances` is not given, and stop and start them when it is (quadlet-artifacts "Network recreation with template instances", design D4). Verify with planner tests for both scenarios.
- [ ] 2.3 Implement reconciliation "Network and volume restart propagation" and quadlet-artifacts "Volume settings note" (design D5). Verify with `tests/integration/test_plan.rs` cases for their scenarios, with the volume note in human and JSON output.
- [ ] 2.4 Allow `podman network rm` in `enforce_plan_boundaries` (reconciliation "Supported mutation actions"). Verify with the new boundaries scenario and a test that an `Unknown` action is still rejected.

## 3. Apply

- [ ] 3.1 In `src/io/apply.rs`, run the pre-flight of design D3 (`podman network inspect <old-name>`, comparing attached containers with the consumers being stopped) before phase 1, and execute `podman network rm`, skipping it when the network does not exist. Verify with a call-logging `podman`/`systemctl` stub in a new `tests/integration/test_network_recreation.rs`: the full call order of the subnet scenario, the rename removing `systemd-lan`, and a foreign container aborting with `blocked: network systemd-lan is in use by <container>` before any file is written.
- [ ] 3.2 Document network recreation, the pre-flight and the volume note in `skill/core-ops-source-repo/SKILL.md`. Verify that the skill-install tests still pass.

## 4. VM scenario

- [ ] 4.1 Add a fixture repo under `tests/fixtures/verification/repos/network-recreation-history/` with `net-v1` (`lan.network` without `NetworkName=`, an `app.container` on it) and `net-v2` (the same with `NetworkName=lan` and a different `Subnet=`), and `tests/fixtures/verification/scenarios/accepted-network-recreation.yaml` (`source: accepted`, class `regression_detection`). Assert after the `net-v2` apply that `podman network ls` lists `lan` and not `systemd-lan`, that `podman inspect app` shows it attached to `lan` with an address in the new subnet, and that a second apply plans no change. Verify with a passing `core-ops-verify run --scenario <file>` on the verification host, and with the 4.1.0 binary failing the attachment assertion.

## 5. Gates

- [ ] 5.1 Run `cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release` and verify it succeeds.
- [ ] 5.2 Run `cargo test` and verify it passes.
- [ ] 5.3 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [ ] 5.4 Run `nix develop -c openspec validate network-change-recreates --strict` and verify the change is valid.

## Workflow follow-up

- Run `openspec archive network-change-recreates` in the PR, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`.
