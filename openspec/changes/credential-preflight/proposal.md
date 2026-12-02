# Proposal

## Why

Units deployed by core-ops increasingly take their secrets from outside the source repository: systemd credentials (`LoadCredentialEncrypted=` from `/etc/credstore.encrypted`) or podman secrets (`Secret=`), provisioned out of band so that no secret is committed. core-ops knows nothing about them. A missing credential shows up only when the unit fails to start in the middle of an apply, after other units were already changed, and `plan` gives no warning beforehand. This is level 1 ("detection only") of the "Secrets UX" follow-up in `docs/follow-ups.md`.

## What Changes

- Planning checks that every credential a desired unit references exists on the host:
  - `LoadCredential=` and `LoadCredentialEncrypted=` with an absolute path, in `.container`, `.pod` and native `.service` units (after drop-in merging): the path must exist.
  - `Secret=` in a `.container`: the podman secret must exist (`podman secret exists`).
- A unit with a missing credential is classified `blocked` with the cause `missing credential: <path>` or `missing podman secret: <name>`.
- `core-ops apply` and `agent` refuse to apply a plan with such an entry, before any mutation, with `blocked: missing credential ...`. Retries stop, as for every `blocked:` failure.
- When the check itself cannot run (for example `plan` without root cannot read a `0700` credstore), the entry gets the note `credential not checked: <reason>` and is not blocked.
- Not included: credential names without an absolute path (resolved by systemd through its credential search path), `ImportCredential=`, `SetCredential=`/`SetCredentialEncrypted=` (inline, nothing to check), and creating secrets (level 3 of the follow-up).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `reconciliation`: "Deterministic action classification" adds missing credentials as a reason for `blocked`; new requirements "Credential pre-flight" and "Missing credentials stop apply".

## Impact

- `src/core/unit.rs`: pure extraction of credential references from unit contents.
- `src/io/observed.rs`: read-only existence checks (`stat`, `podman secret exists`) recorded in observed state.
- `src/core/planner.rs` and `src/core/reconcile.rs`: the `blocked` classification and the pre-mutation refusal.
- `skill/core-ops-source-repo/SKILL.md`: document how to reference credentials so they are checked.
- Tests: extraction, planning and apply tests, plus an accepted VM scenario.

## Release

- Intent: minor
- Note: `plan` and `apply` now check that credentials referenced by absolute `LoadCredential=`/`LoadCredentialEncrypted=` paths and podman `Secret=` names exist; a unit with a missing credential is blocked and apply stops before changing anything.
