# Proposal

## Why

The README grew one section per feature and now reads like a spec index: twelve fixed headings, the badges under a `## Credibility` heading halfway down, no picture of how the parts fit, and nothing that shows the tool in use. Its release section still describes the retired `changes/` fragments and `core-ops-release promote`. PR #33 (spec/018, Spec Kit era) rewrote it around operator understanding but stalled at v2.2 and no longer applies. This change carries its ideas over to the current 5.x behavior.

## What Changes

- Restructure `README.md` around the questions an operator asks in order: what it is (with a recorded demo), how it works (diagram), why it exists, what it is not, trying an example, installing, then the detail sections (templates, Quadlet directory ownership) and the trust and release model.
- Badges move directly under the tagline. The artifact table and verification environment move into `## Trust and release model`, which replaces `## Credibility`, `## Minimal Trust Story` and `## Release & Verification Model`.
- `## Installation (Current Phase)` and `## First Interaction` become `## Quick start`. `## What is CoreOps?` and `## What CoreOps Does` become the untitled introduction plus `## How it works`.
- The release text describes the current governance: archived OpenSpec changes, `core-ops-release prepare`, and publication on master push.
- Add a recorded terminal demo (`docs/assets/core-ops-demo.cast` and its rendered GIF) of `plan`, `apply` and a converged re-`plan` of `examples/01-caddy-whoami` on Fedora CoreOS, with `docs/record-demo.sh` to re-record it. `asciinema` and `agg` join the dev shell.
- `release-metadata.json` points `credibility_location` at `README.md#trust-and-release-model`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `distribution`: README heading set, badge and artifact-table placement, installation and first-check section names, examples ordering, and the `credibility_location` value; new requirement for the recorded demo.

## Impact

- `README.md`, `docs/record-demo.sh`, `docs/assets/`, `flake.nix`.
- `.github/workflows/ci.yml` and `tests/fixtures/distribution/release-metadata.json`: the `credibility_location` value.
- README tests under `tests/integration/test_distribution_*.rs` and `tests/fixtures/distribution/entrypoint-snapshot.md`.
- No host behavior changes.

## Release

- Intent: patch
- Note: The README is reorganized around how CoreOps works, with a diagram and a recorded terminal demo, and describes the current release process.
