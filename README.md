# CoreOps

<p align="center">
  <img src="docs/core-ops.svg" alt="CoreOps logo" width="160">
</p>

<p align="center">
  <strong>Host-native convergence for systemd-based systems</strong>
</p>

---

## What is CoreOps?

CoreOps is a convergence engine for systemd-based hosts.

It takes a declared system state and makes the host match it —  
without hiding systemd, without introducing a new orchestration layer,  
and without requiring image rebuilds for every change.

If you are managing Fedora CoreOS or similar systems and find yourself
choosing between:

- rebuilding images for every iteration, or  
- drifting into imperative host configuration  

CoreOps exists in that gap.

---

## Why CoreOps Exists

Systemd-based hosts already have a clear operating model:

- units define behavior  
- the system converges toward that definition  

But most tooling around them does one of two things:

- replaces the model (Kubernetes, orchestration layers)  
- ignores it (imperative configuration management)  

CoreOps stays inside that model.

It treats systemd and Quadlet as the source of truth and builds a
convergence workflow around them instead of replacing them.

---

## What CoreOps Does

- Converges host-managed workloads declaratively  
- Works with systemd-native and Quadlet-native workflows  
- Produces inspectable plans, reports, and machine-readable output  
- Preserves provenance and reconciliation state for later audit  
- Executes VM-backed verification scenarios against real systems  

---

## What CoreOps Is Not

- Kubernetes or general container orchestration  
- A replacement for systemd  
- Generic imperative configuration management (e.g. Ansible-style)  
- A custom templating language or DSL  
- Fleet orchestration across many hosts (at this stage)  

---

## Supported Systems

- **Supported:** Fedora CoreOS  
- **Expected to work:** other systemd-based hosts (untested)  
- **Unsupported:** non-systemd environments  

CoreOps operates directly on host-level systemd state and running CoreOps from
a container is not a supported consumption method.

---

## Credibility

[![CI](https://github.com/outergod/core-ops/actions/workflows/ci.yml/badge.svg?branch=master)](https://github.com/outergod/core-ops/actions/workflows/ci.yml)
[![E2E Gate](https://github.com/outergod/core-ops/actions/workflows/e2e-gate.yml/badge.svg)](https://github.com/outergod/core-ops/actions/workflows/e2e-gate.yml)
[![Latest Release](https://img.shields.io/github/v/release/outergod/core-ops)](https://github.com/outergod/core-ops/releases/latest)

| Signal | Value |
|--------|-------|
| Published artifacts | `x86_64 raw binary`, `aarch64 raw binary`, `x86_64 tar.gz + checksums`, `aarch64 tar.gz + checksums` |
| Verification environment | `fedora-coreos-self-hosted@2026-04-fcos` |

This section is the stable credibility surface for outside evaluators. The badges
above reflect live CI health and the latest published release version and update
automatically as the project evolves.

---

## First Interaction

After installing the binary:

```bash
core-ops --version
core-ops status
``` 

A valid installation should:

* report a build identity
* expose current system state
* produce stable, inspectable output

---

## Real-World Examples

Five real-world homelab setups translated into the source-repository
layout. Each is runnable via stateless `--source-repo` invocation
without `core-ops init`. See `examples/<NN-slug>/README.md` for setup
intent, sources, and known limitations.

* [`examples/01-caddy-whoami`](examples/01-caddy-whoami) — Caddy reverse proxy fronting whoami (single-Container baseline).
* [`examples/02-nextcloud`](examples/02-nextcloud) — Nextcloud + Postgres + Redis + Traefik (multi-Container, intra-service network, persistent storage).
* [`examples/03-immich`](examples/03-immich) — Immich photo server with ML worker (GPU device, multi-network).
* [`examples/04-traefik-authelia`](examples/04-traefik-authelia) — Traefik + Authelia + protected backend (cross-service ForwardAuth composition).
* [`examples/05-observability`](examples/05-observability) — Prometheus + Grafana + node-exporter + cadvisor (host-scope sidecars).

Try one without committing to anything:

```sh
core-ops plan --source-repo examples/01-caddy-whoami --host example
```

No prior `core-ops init` required; nothing is written under
`/var/lib/core-ops/`. To switch into long-lived tracking mode after
copying an example to your own setup directory, run
`git init && core-ops init <path> <ref>` once.

---

## Template Units

A unit file whose stem ends in `@` is a template: `site-build@.container`,
`cache@.volume`, `lan@.network`, or native `.socket`, `.timer`, `.path` and
`.target` templates. Template `.pod`, `.mount` and `.automount` files are
rejected, and so are `.volume`, `.network` and `.pod` instance files such as
`cache@main.volume`. A `.container` instance file such as
`site-build@main.container` is an ordinary container.

CoreOps writes a template and reloads systemd, but never starts, stops,
queries or verifies the template unit itself. Something else starts its
instances (`site-build@main.service`), for example a timer or another unit.

* `plan` lists each running instance under its template.
* When a template, or a config file it references, changes, running instances
  keep the old definition until their next start.
  `apply --restart-instances` restarts them after the reload, and
  `plan --restart-instances` previews it. `agent` accepts the same flag or
  `CORE_OPS_RESTART_INSTANCES=1`, for example from a drop-in on
  `core-ops.service`.
* When a template is removed, its running instances are stopped first.

Quadlet names volume and network templates `<name>-volume@.service` and
`<name>-network@.service`. A container cannot reference them by file name, so
wire them by hand:

```ini
[Unit]
Requires=cache-volume@%i.service
After=cache-volume@%i.service

[Container]
Volume=systemd-cache-%i:/cache
```

Volume template instances are never stopped or restarted, like volumes.

---

## Installation (Current Phase)

CoreOps is currently distributed as direct binaries for `x86_64` (`amd64`)
and `aarch64` (`arm64`).

Download the published release bundle for your target architecture. A supported
bundle includes:

- `core-ops-linux-<arch>`
- `core-ops.service`
- `core-ops.timer`
- `LICENSE`
- `CHANGELOG.md`
- `README.md`

```bash
tar -xzf core-ops-linux-<arch>.tar.gz
install -m 0755 core-ops-linux-<arch> /usr/local/bin/core-ops
install -m 0644 core-ops.service /etc/systemd/system/core-ops.service
install -m 0644 core-ops.timer /etc/systemd/system/core-ops.timer
```

No external runtime dependencies are required beyond a supported host.

For unattended host-native execution, the supported integration path uses the
published canonical `core-ops.service` and `core-ops.timer` units (also
available in `systemd/` in this repository). Initialize once, then enable the
timer:

```bash
# One-time setup: persist repository and tracking ref
core-ops init <repository-url> <ref>

# Install and enable the timer
install -m 0644 core-ops.service /etc/systemd/system/core-ops.service
install -m 0644 core-ops.timer /etc/systemd/system/core-ops.timer
systemctl daemon-reload
systemctl enable --now core-ops.timer
```

To override the quadlet directory or other defaults, use a systemd drop-in:

```bash
systemctl edit core-ops.service
```

### Quadlet directory ownership

CoreOps writes Quadlet files only into its managed root,
`/etc/containers/systemd/core-ops/`, and never stops, rewrites or removes a
Quadlet file outside it. Podman's generator reads that subdirectory like the
top level. CoreOps still scans the generator's search paths for files that
would interfere with a managed unit:

- A same-named file elsewhere shadows the managed one, so the artifact is
  reported `blocked` with `shadowed by <path>`.
- A foreign `<unit>.<ext>.d/` drop-in directory is reported on the plan entry
  as `modified by drop-in <path>`.

**Upgrading from releases before 5.0.0.** On a host initialized with
`core-ops init`, the first apply after the upgrade moves every top-level file
that an earlier release wrote into `core-ops/`. Units whose contents are
unchanged are not restarted. Files an earlier release wrote that are no longer
desired are removed. On a host set up by another tool, run
`core-ops plan --adopt`, check that every same-named top-level file shows
`adopted from <path>`, then run `core-ops apply --adopt` once. The agent never
adopts on its own. To roll back to an earlier binary, first move the files from
`core-ops/` back to the top level by hand, because earlier releases treat the
subdirectory as stale.

---

## Minimal Trust Story

CoreOps modifies host-level systemd and Quadlet artifacts in explicitly
configured locations.

Operators can audit behavior through:

* plan output before changes
* apply and verification reports during changes
* persisted provenance and status after changes
* release identity and changelog continuity

Recovery is expected to happen through explicit reconciliation and
documented retry/rollback behavior — not silent mutation.

---

## Release & Verification Model

CoreOps defines its public guarantees through:

* a maintained specification
* executable verification scenarios
* a release gate

A build is only considered distribution-ready once the release gate passes.

The verification environment is versioned to detect drift over time.

Releasable changes declare explicit SemVer intent in the `## Release` section
of an archived OpenSpec change, and the same change set carries the derived
`Cargo.toml` version and `CHANGELOG.md` section.

Maintainers and CI validate this contract through the dedicated helper binary:

```bash
cargo run --bin core-ops-release -- validate
```

Once a feature PR lands on `master`, the post-merge release job promotes the
rendered `[Unreleased]` block to a new `[<version>] - <date>` section, removes
the consumed fragments under `changes/`, and publishes the GitHub Release at
the merge commit (which also creates the git tag). Maintainers do not edit
`CHANGELOG.md` after the `[Unreleased]` block — `core-ops-release promote`
owns that transition and is idempotent on re-run.

---

## Target Audience

* Homelab operators working with systemd-based hosts
* Small and medium infrastructure teams
* Operators who prefer inspectable, host-native workflows

---

## AI Authorship

CoreOps is developed with AI assistance.

AI influences how the system is produced, not how it behaves.

Behavioral guarantees come from:

* the specification
* the test corpus
* the release gate

---

## License

CoreOps is licensed under the GNU Affero General Public License v3 or later
(AGPLv3+).

See [LICENSE](LICENSE).

---

## Further Reading

* [CHANGELOG.md](CHANGELOG.md)
* [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)
* [docs/development.md](docs/development.md)

Externally visible changes are tracked in [CHANGELOG.md](CHANGELOG.md) using
Keep a Changelog format.
