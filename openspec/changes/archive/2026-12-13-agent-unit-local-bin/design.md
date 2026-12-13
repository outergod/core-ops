# Design

## Context

See proposal.md (Why). The release workflow copies `systemd/core-ops.service` unchanged into `dist/` and the per-architecture bundle. The README install steps put the binary in `/usr/local/bin` and copy the unit to `/etc/systemd/system/`. The VM verification harness invokes `core-ops` directly over SSH (`core_ops_binary` in `src/core/verification_model.rs`) and never starts the shipped unit, which is why no gate caught the mismatch.

## Goals / Non-Goals

**Goals:**
- A host installed exactly as the README says runs the agent successfully.
- A test fails if the unit and the README install path drift apart again.

**Non-Goals:**
- **Packaging** (RPM, sysext) that installs to `/usr/bin`. Not offered today. Such a package would ship its own unit.
- **Running the shipped unit in the VM harness.** Worth doing, but it changes the harness's install procedure; tracked separately.

## Decisions

### D1. Absolute `/usr/local/bin/core-ops`
- *Alternative*: a bare `ExecStart=core-ops agent`, which systemd resolves through its fixed search path (`/usr/local/bin` before `/usr/bin`) and which would work for both install locations. Rejected: what runs depends on which copies exist, so a stale binary in `/usr/local/bin` silently shadows a newer one in `/usr/bin`. That is the kind of implicit behaviour the constitution avoids, and `/usr/bin` is not a supported install location anyway.
- *Alternative*: change the README to install into `/usr/bin`. Rejected: impossible on Fedora CoreOS, the supported platform.

### D2. Pin the agreement in a test
Extend `tests/integration/test_systemd_units.rs` to read the README install command's target path and assert that the unit's `ExecStart=` starts with it.

## Risks / Trade-offs

- [A host that installed to `/usr/bin` (possible only on non-FCOS systems) copies the new unit and the agent fails with `203/EXEC`] → Called out in the release note. Fix by moving the binary or overriding `ExecStart=` in a drop-in.

## Constitution Check

- **4 Explicit effects and failure**: an absolute path, no search-path resolution.
- **8 Safe defaults**: the shipped unit works with the documented installation.
- **9 Conservative public evolution**: the documented install contract (README, distribution spec) is unchanged; only the unit is corrected to match it. Patch.
