# Changelog

All notable changes to this project will be documented in this file.

The format is based on Keep a Changelog, and this project uses semantic
versioning for public release policy decisions.

## [5.0.1] - 2026-12-14

### Changed

- The README is reorganized around how CoreOps works, with a diagram and a recorded terminal demo, and describes the current release process.

## [5.0.0] - 2026-12-13

### Changed

- Native unit files (`.socket`, `.timer` and others) in the Quadlet directory are no longer read as managed state, so they can no longer shadow the real unit of the same name; two Quadlet files with the same unit name now fail planning.
- core-ops now owns only its managed Quadlet root (`/etc/containers/systemd/core-ops/` by default) and never touches Quadlet files outside it; files written by earlier releases are adopted into it.

## [4.1.2] - 2026-12-13

### Changed

- The shipped `core-ops.service` now runs `/usr/local/bin/core-ops agent`, the install path the README documents, instead of `/usr/bin/core-ops`, which does not exist on Fedora CoreOS and made every agent run fail with `203/EXEC`.

## [4.1.1] - 2026-12-13

### Changed

- Generated mount dependencies now place `RequiresMountsFor=` in `[Unit]`, where systemd honours it, instead of `[Service]`, where it was ignored with an "Unknown key" warning; mount consumers restart once on the first apply after upgrading.

## [4.1.0] - 2026-11-30

### Changed

- `systemd/` now accepts native `.service` units, activated like containers: on-demand when a managed timer or path names them or they set `[X-CoreOps] Activation=on-demand`, socket-activated by a same-stem socket, and enabled when their `[Install]` names a target.

## [4.0.0] - 2026-11-30

### Changed

- Native units with an `[Install]` section (timers, sockets, paths, targets, mounts) are now enabled on create and change, disabled on removal, and re-enabled when found disabled, so they survive reboots. core-ops no longer leaves their enablement to the operator: the first apply after upgrading enables every such unit that is not enabled or masked.

## [3.3.0] - 2026-11-30

### Changed

- Run-once containers triggered by a managed timer or path, or marked `[X-CoreOps] Activation=on-demand`, are no longer started on deploy or recovered when inactive; a failed last run (`Result=`) is reported instead.

## [3.2.1] - 2026-11-30

### Changed

- Plan and apply no longer report a socket's unchanged consumer as restarted when the socket changes; the socket entry's `activated_service` shows what happens to its service.

## [3.2.0] - 2026-11-29

### Changed

- Adding or changing a `.socket` whose service is running no longer fails apply: core-ops stops the service, (re)starts the socket and starts the service again, shown as `activated_service` in plan.

## [3.1.0] - 2026-11-29

### Changed

- Fix `core-ops-verify` steps stalling on large command output, and disable automatic OS updates on verification guests so they no longer reboot mid-run.
- Support template quadlets and template units (`name@.container`, `.volume`, `.network` and native kinds): core-ops writes and reloads them without starting or querying the template, lists running instances in `plan`, stops them on removal, and restarts them on a template or config change with the new `--restart-instances` flag.

## [3.0.0] - 2026-11-28

### Changed

- Release governance now derives release intent from OpenSpec changes. The `changes/` fragments, `core-ops-release promote` and `core-ops-release changelog` are removed; `core-ops-release prepare` writes the version bump and CHANGELOG section in the PR, and CI only tags and publishes.

## [2.2.4] - 2026-05-07

### Changed

- Unify init'd and stateless apply dispatch behind a single `ApplyTarget` abstraction so `core-ops apply --source-repo PATH` gains the streaming + interactive output that `core-ops apply` (init'd) has had since spec/006. Previously stateless apply printed a single wall-of-text summary at the end regardless of TTY state because `apply_with_report_stateless` was a separate batch-only entry point that never picked up the spec/006 streaming/interactive variants.

## [2.2.3] - 2026-05-07

### Changed

- Stateless `plan` and `apply` no longer flag a healthy host as "recovery from failed initial apply"; introduce `ApplyRunDisplayState::Stateless` so the rendered header carries only the `(stateless)` path-based provenance prefix when the host has converged objects but no `/var/lib/core-ops/` baseline. Empty-host invocations continue to render `(first run)` as before.

## [2.2.2] - 2026-05-07

### Changed

- Wire `immich-db-password` Podman secret + `DB_PASSWORD_FILE` env var into `examples/03-immich/services/immich-server/quadlet/immich-server.container`; without these, `immich-server` could never authenticate to the Postgres database started by `immich-database.container` and entered a restart loop with `password authentication failed for user "immich"`.

## [2.2.1] - 2026-05-07

### Changed

- Fix `examples/03-immich` postgres image tag (`:16` -> `:16-vectorchord0.3.0-pgvector0.8.0-pgvectors0.2.0`); the previous tag did not exist on `ghcr.io/immich-app/postgres` and prevented the canonical Immich walkthrough from applying end-to-end on a clean host.

## [2.2.0] - 2026-05-06

### Changed

- Add stateless `--source-repo <PATH>` flag for plan/apply/explain plus five real-world homelab examples under `examples/<NN-slug>/`.

## [2.1.1] - 2026-05-04

### Changed

- Verifier no longer fails on socket-activated services that are correctly Inactive (their listening sockets are Active and will trigger the service on demand); ConfigFile and SocketDropIn workloads no longer contribute alias entries that misattribute real service failures to their config files

## [2.1.0] - 2026-05-03

### Changed

- Add `core-ops-release promote` subcommand and wire it into CI so the post-merge release job auto-promotes [Unreleased] → [version], removes consumed fragments, and publishes the GitHub Release without manual coordination

## [2.0.0] - 2026-05-03

### Changed

- Formalize source repository layout (payload-kind subdirs, optional service.yaml, host overlays mirroring service shape); remove legacy parser (quadlets/, quadlet-overrides/, hosts/<h>/overrides/); add `core-ops skill install` subcommand emitting an agentskills.io-standard bundle; ship four in-tree example shapes (minimal, variant-config-root, multi-unit, host-overlay) plus `scripts/migrate-legacy-source-repo.sh` for one-pass conversion of legacy repositories

## [0.8.2] - 2026-04-12

### Fixed

- Config-file changes, removals, and additions (when the dependent container was already
  running) now correctly schedule `RestartUnit` actions for dependent containers during
  `apply`. Previously, the planner emitted only `WriteQuadlet` for `ConfigFile` diffs,
  leaving services silently running with stale configuration
- Apply report no longer falsely shows `restarted` for containers that were not actually
  restarted; a failed restart now correctly surfaces as `failed` in apply output

## [0.8.1] - 2026-04-12

### Fixed

- Short commit SHAs (e.g. `454ac5f1`) are now accepted as `--rev` input; previously
  the loader treated all revision inputs as fetchable refspecs, causing short and full
  SHAs to fail on most Git servers

## [0.8.0] - 2026-04-11

### Changed

- Add the `core-ops-release` helper binary for machine-checkable SemVer and changelog governance
- Unified CI validation and release publication into a single `ci.yml` workflow: build matrix
  produces cross-compiled artifacts (x86_64, aarch64) on every PR; release job on master push
  creates a GitHub Release with binary assets and CHANGELOG-sourced release notes
- Replace static README Credibility table values with live CI status, E2E gate status, and
  latest release version badges
- Retire `release-binary.yml`; `ci.yml` is now the sole workflow for both validation and publication

## [0.7.0] - 2026-04-11

### Changed

- Add the `core-ops-release` helper binary for machine-checkable SemVer and changelog governance

## [0.6.0] - 2026-04-07

### Added

- Dedicated VM-backed verification harness entrypoint
- Accepted verification scenarios for convergence, upgrade, reboot, timeout,
  and infrastructure-failure classes
- Machine-readable verification run output and readiness evidence artifacts

### Fixed

- Serial-console readiness parsing for prefixed console lines
- Retry behavior for transient console-read failures during readiness

## [0.5.0] - 2026-03-31

### Added

- Explainable reconcile interfaces
- Deterministic reconcile and retained state tracking

## [0.4.0] - 2026-03-26

### Added

- Canonical persisted provenance snapshots
- Mount-aware reconciliation semantics

### Fixed

- False-positive exit-code behavior around provenance and mount-management flows
- Automount handling issues discovered during native mount-management rollout

## [0.3.0] - 2026-03-24

### Added

- Canonical reconcile provenance and persisted status snapshots
- Machine-readable status output based on authoritative persisted state
- Release-policy and provenance traceability guidance for externally visible changes

## [0.2.0] - 2026-03-23

### Added

- Host-native systemd agent execution with canonical `core-ops.service` and
  `core-ops.timer` contracts
- Layered overrides for service selection and host-specific drop-ins
- Structured CLI surfaces for planning and applying against selected hosts

### Changed

- Unit and contract naming standardized around `core-ops` instead of
  `core-ops-agent`

## [0.1.0] - 2026-03-18

### Added

- Initial `core-ops` CLI scaffold and repository constitution
- GitOps-style Quadlet reconciliation foundation for systemd-based hosts
- Basic journald logging and temporary-workspace support for controller runs
