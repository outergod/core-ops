# CoreOps

<p align="center">
  <img src="docs/core-ops.svg" alt="CoreOps logo" width="160">
</p>

<p align="center">
  <strong>GitOps-style service management for systemd hosts</strong>
</p>

<p align="center">
<a href="https://github.com/outergod/core-ops/actions/workflows/ci.yml"><img src="https://github.com/outergod/core-ops/actions/workflows/ci.yml/badge.svg?branch=master" alt="CI"></a>
<a href="https://github.com/outergod/core-ops/actions/workflows/e2e-gate.yml"><img src="https://github.com/outergod/core-ops/actions/workflows/e2e-gate.yml/badge.svg" alt="E2E Gate"></a>
<a href="https://github.com/outergod/core-ops/releases/latest"><img src="https://img.shields.io/github/v/release/outergod/core-ops" alt="Latest Release"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--or--later-blue" alt="License: AGPL-3.0-or-later"></a>
</p>

CoreOps takes a Git repository of [Quadlet] files, systemd units, drop-ins and
config files, shows what would change on the host, and then makes the host
match the repository.

It is for people who already run services with systemd and Podman, but want:

- `core-ops plan`: see exactly what would be created, changed or removed
- `core-ops apply`: make the host match the repository
- `core-ops status`: see which Git revision produced the current host state

CoreOps does not replace systemd. It writes the files you would otherwise
manage by hand, then lets systemd run the services.

[Quadlet]: https://docs.podman.io/en/latest/markdown/podman-systemd.unit.5.html

<p align="center">
  <img src="docs/assets/core-ops-demo.gif" alt="Terminal demo: core-ops plan, apply and a converged re-plan of examples/01-caddy-whoami on Fedora CoreOS" width="820">
</p>

The demo is recorded from [`docs/assets/core-ops-demo.cast`](docs/assets/core-ops-demo.cast)
(play it with `asciinema play`) by [`docs/record-demo.sh`](docs/record-demo.sh).

---

## How it works

```mermaid
flowchart LR
  GIT[Git repository<br/>services/ + hosts/]
  CORE[core-ops<br/>plan / apply]
  QUADLET[Quadlet files<br/>/etc/containers/systemd/core-ops/]
  UNITS[native units<br/>/etc/systemd/system/]
  HOST[systemd<br/>running services]
  STATUS[(status + audit<br/>/var/lib/core-ops/)]
  GIT --> CORE
  CORE --> QUADLET
  CORE --> UNITS
  QUADLET --> HOST
  UNITS --> HOST
  CORE -.-> STATUS
```

Read left to right:

1. A source repository holds one directory per service under `services/`
   (`quadlet/`, `systemd/` and `config/`) and one per host under `hosts/`. A
   host's `host.yaml` selects its services, and the host directory can add
   drop-ins on top of them.
2. `core-ops plan` evaluates the repository for one host, compares it with the
   host and prints every create, update and delete with a content diff. It
   changes nothing.
3. `core-ops apply` writes Quadlet files (`.container`, `.volume`, `.network`,
   `.pod`) into its own directory, `/etc/containers/systemd/core-ops/`, and
   native units (`.service`, `.socket`, `.timer`, `.path`, `.target`, `.mount`,
   `.automount`) into `/etc/systemd/system/`. It reloads systemd, then starts,
   restarts or stops exactly the units the plan named, and verifies that they
   run.
4. The result, including the Git revision it came from, is recorded in
   `/var/lib/core-ops/status.json` and shown by `core-ops status`.

On a host that tracks a repository (`core-ops init`), the shipped
`core-ops.timer` runs `core-ops agent` periodically, which fetches the
tracking ref and applies it.

`core-ops skill install` installs an agent skill that teaches coding agents
the source repository layout.

---

## Why CoreOps exists

Running services directly on a systemd host works well, especially on Fedora
CoreOS: systemd starts services, Podman runs containers, and Quadlet describes
containers as units.

The hard part is keeping the host in sync over time. After a while you have
container units, networks, volumes, drop-ins, config files, host-specific
changes and manual edits, and you want to know:

- What should be on this host?
- What is actually on this host?
- What would change if I applied the repository?
- Which Git revision produced the current state?

Rebuilding an image for every change is slow, and imperative configuration
management drifts. CoreOps stays inside the systemd model instead: units
define behavior, and the host converges toward that definition.

---

## What CoreOps Is Not

- Kubernetes or general container orchestration
- A replacement for systemd
- Generic imperative configuration management (e.g. Ansible-style)
- A custom templating language or DSL
- Fleet orchestration across many hosts (at this stage)

---

## Real-world examples

Five homelab setups translated into the source repository layout. See
`examples/<NN-slug>/README.md` for intent, sources and known limitations.

* [`examples/01-caddy-whoami`](examples/01-caddy-whoami) — Caddy reverse proxy fronting whoami (single-Container baseline).
* [`examples/02-nextcloud`](examples/02-nextcloud) — Nextcloud + Postgres + Redis + Traefik (multi-Container, intra-service network, persistent storage).
* [`examples/03-immich`](examples/03-immich) — Immich photo server with ML worker (GPU device, multi-network).
* [`examples/04-traefik-authelia`](examples/04-traefik-authelia) — Traefik + Authelia + protected backend (cross-service ForwardAuth composition).
* [`examples/05-observability`](examples/05-observability) — Prometheus + Grafana + node-exporter + cadvisor (host-scope sidecars).

Try one from a checkout of this repository without committing to anything:

```sh
core-ops plan --source-repo examples/01-caddy-whoami --host example
```

No prior `core-ops init` is required, and nothing is written under
`/var/lib/core-ops/`. To track your own repository later, copy an example,
`git init` it, and run `core-ops init <path> <ref>` once.

---

## Quick start

CoreOps is distributed as release bundles for `x86_64` (`amd64`) and
`aarch64` (`arm64`). Download the bundle for your architecture from the
[latest release](https://github.com/outergod/core-ops/releases/latest). It
contains:

- `core-ops-linux-<arch>`
- `core-ops.service`
- `core-ops.timer`
- `LICENSE`
- `CHANGELOG.md`
- `README.md`

Install the binary and the units:

```bash
tar -xzf core-ops-linux-<arch>.tar.gz
install -m 0755 core-ops-linux-<arch> /usr/local/bin/core-ops
install -m 0644 core-ops.service /etc/systemd/system/core-ops.service
install -m 0644 core-ops.timer /etc/systemd/system/core-ops.timer
systemctl daemon-reload
```

No external runtime dependencies are required beyond a supported host. Check
the installation:

```bash
core-ops --version
core-ops status
```

A valid installation reports a build identity, exposes current system state
and produces stable, inspectable output.

To run CoreOps unattended, point it at your repository once and enable the
timer:

```bash
# One-time setup: persist repository and tracking ref
core-ops init <repository-url> <ref>

systemctl enable --now core-ops.timer
```

To override the Quadlet directory or other defaults, use a drop-in:

```bash
systemctl edit core-ops.service
```

### Supported systems

- **Supported:** Fedora CoreOS
- **Expected to work:** other systemd-based hosts (untested)
- **Unsupported:** non-systemd environments

CoreOps operates directly on host-level systemd state, and running CoreOps from
a container is not a supported consumption method.

---

## Template units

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

## Quadlet directory ownership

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

## Trust and release model

CoreOps modifies host-level systemd and Quadlet artifacts in explicitly
configured locations, so it is intentionally conservative. You can audit it
through:

* plan output before changes
* apply and verification reports during changes
* persisted provenance and status after changes
* release identity and changelog continuity

Recovery happens through explicit reconciliation and documented retry and
rollback behavior, not silent mutation: if something is wrong, fix or revert
the repository and apply again.

| Signal | Value |
|--------|-------|
| Published artifacts | `x86_64 raw binary`, `aarch64 raw binary`, `x86_64 tar.gz + checksums`, `aarch64 tar.gz + checksums` |
| Verification environment | `fedora-coreos-self-hosted@2026-04-fcos` |

Public behavior is defined by the specifications under
[`openspec/specs/`](openspec/specs) and proven by VM-backed verification
scenarios that run against real Fedora CoreOS guests. A protected E2E gate runs
the accepted scenarios on every non-draft pull request, and the verification
environment is versioned to detect drift.

Every change that touches the shipped product archives an OpenSpec change
whose `## Release` section declares its SemVer intent. The same pull request
carries the resulting `Cargo.toml` version and `CHANGELOG.md` section, which
`core-ops-release prepare` derives and `core-ops-release validate` checks. When
such a change lands on `master`, CI publishes the GitHub Release for that
version with the binaries built in the same run.

---

## AI Authorship

CoreOps is developed with AI assistance.

AI influences how the system is produced, not how it behaves.

Behavioral guarantees come from:

* the specification
* the test corpus
* the release gate

---

## Target audience

* Homelab operators working with systemd-based hosts
* Small and medium infrastructure teams
* Operators who prefer inspectable, host-native workflows

---

## License

CoreOps is licensed under the GNU Affero General Public License v3 or later
(AGPLv3+).

See [LICENSE](LICENSE).

---

## Further reading

* [CHANGELOG.md](CHANGELOG.md)
* [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)
* [docs/development.md](docs/development.md)

Externally visible changes are tracked in [CHANGELOG.md](CHANGELOG.md) using
Keep a Changelog format.
