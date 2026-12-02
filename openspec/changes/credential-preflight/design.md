# Design

## Context

See proposal.md (Why). Classification is pure over desired and observed state (reconciliation/Deterministic action classification). Observed state is gathered in `src/io/observed.rs`, which already queries systemd read-only. `plan` must not mutate the host (reconciliation/Plan has no side effects), but it may read. A `blocked:` failure detail stops retries (reconciliation/Blocked convergence). Credstore directories are typically mode `0700` and readable only by root.

## Goals / Non-Goals

**Goals:**
- A missing credential is reported by `plan` and stops `apply` before anything changes.

**Non-Goals:**
- **Non-absolute credential names.** systemd resolves them through its own search path, which depends on the systemd version and on credentials passed to the service manager. Checking them would mean reimplementing that resolution.
- **Content checks.** core-ops does not decrypt or validate credentials. Existence is enough to catch the common failure.
- **Creating credentials or secrets.**

## Decisions

### D1. Credentials are observed state
Credential references are extracted from desired contents by a pure function. For each one, observation records whether it exists (`stat` for paths, `podman secret exists <name>` for secrets) or why the check failed. Classification then stays a pure function of desired and observed state.
- *Alternative*: check in apply only. Rejected: `plan` would still not show the problem.

### D2. Which directives
- `LoadCredential=ID:PATH` and `LoadCredentialEncrypted=ID:PATH` with an absolute `PATH`, in the `[Service]` section of `.container`, `.pod` and native `.service` units. A `PATH` may name a directory (systemd then loads every file in it), so any existing file or directory counts.
- `Secret=NAME[,options]` in the `[Container]` section of a `.container`. The name is the part before the first comma.
- Templates are checked like other units. Specifiers (`%i`, `%d` and others) in a path make the reference unchecked, with a note, because the path is not known until an instance starts.

### D3. A missing credential blocks the whole apply
Any `blocked` entry caused by a missing credential makes `apply` fail with `blocked: missing credential <path> for <unit>` before the first mutation, even when that unit is unchanged.
- *Why.* A unit with a missing credential fails at its next start, and apply cannot fix that. Changing other units first leaves a half-applied revision.
- *Alternative*: block only when the plan starts or restarts the unit. Rejected: a running unit with a deleted credential is a time bomb the operator should hear about now, and the rest of the revision may depend on it.
- *Alternative*: warn only. Rejected: it does not prevent the failure mode.

### D4. Unchecked is not missing
When a check fails for a reason other than "does not exist" (permission denied, `podman` unavailable, a specifier in the path), the entry gets the note `credential not checked: <reason>` and keeps its classification. `plan` run without root thus stays usable.

## Risks / Trade-offs

- [One missing secret halts convergence of the whole host under `agent`] → Intended (D3). The status snapshot and journal name the credential.
- [A credential provisioned by a unit that runs before the consumer, in the same boot] → It is missing at plan time, so the consumer is blocked. Such setups must provision credentials before core-ops applies, the same as any other out-of-band secret.

## Constitution Check

- **1 Functional core**: extraction and classification are pure. Existence checks are read-only observation.
- **4 Explicit effects and failure**: a missing credential is a named `blocked` cause, before any mutation.
- **7 Observability**: `plan` shows missing and unchecked credentials per unit.
- **8 Safe defaults**: apply refuses to half-apply a revision that cannot start.
- **9 Conservative public evolution**: a source repository that applied before and has all its credentials behaves the same. Additive, so minor.
