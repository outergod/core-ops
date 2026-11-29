# Design

## Decisions

### D1: Drain both pipes on reader threads
`run_output_with_timeout` spawns one thread per pipe that reads to EOF, polls `try_wait` until the deadline as before, and joins the readers once the child exits.
- *Alternative: non-blocking reads in the poll loop.* Rejected. It needs `libc`/`fcntl` handling and a manual select loop; two threads are a few lines of std.
- *Alternative: redirect output to temp files.* Rejected. Adds file cleanup and still needs a read after exit.

On timeout the readers are not joined: after the kill a grandchild can still hold a pipe, and the thread ends once it closes.

### D2: Disable Zincati in the Ignition templates
Both harness templates write `/etc/zincati/config.d/90-disable-auto-updates.toml` with `[updates] enabled = false`, the documented Fedora CoreOS switch.
- *Alternative: mask `zincati.service` in each scenario.* Rejected. Every scenario would need it, and a scenario-level step runs after boot, so an update already in progress can still finish.
- *Alternative: refresh the base image.* Rejected. A newer image only delays the next update.

`infra/ignition/minimal.bu.tpl` is the manual UAT template from `docs/development.md` and stays unchanged.

## Constitution Check

- **4 Explicit effects and failure**: a step now fails or times out for its own reasons, not because of its output size.
- **8 Safe defaults**: guests stop changing their OS under a running scenario.
- **10 Tests define the contract**: a unit test covers a command whose output exceeds a pipe; the rerun of `accepted-template-quadlet-lifecycle` without its Zincati step covers the template change. **Exemption** from a new accepted scenario: no core-ops host behavior changes.
