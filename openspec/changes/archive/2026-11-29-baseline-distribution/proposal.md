# Proposal

## Why

core-ops has no OpenSpec baseline for how it reaches operators. The behavior is described only in the frozen Spec Kit features 010-distribution-readiness, 011-semver-changelog-governance and 012-unify-ci-release, and parts of those have since been replaced. This change records the distribution behavior that the code, workflows, repository materials and tests implement today, checked against all three features.

## What Changes

- Adds the `distribution` capability spec. It covers the public README entrypoint (sections, support boundary, credibility badges, installation and first-interaction docs), licensing and the code of conduct, the changelog format, the `--version` build identity, the CI build/test/governance job, the per-architecture release bundle and workflow artifacts, the asset set every published release carries, and the protected E2E release gate with its verification-environment identity check. The gate refers to `verification-harness` for the `core-ops-verify validate-environment` contract.
- The release-governance rules from 011 and 012 are not restated. They map to the existing `release-governance` spec, and the ledger marks the ones that were replaced as superseded.
- Adds ADDED requirements to `release-governance` for the publication guards the CI `release` job already implements but that spec does not state: the job runs only on master pushes, releases are published only from the CI workflow, a stuck draft release blocks publication, and a missing CHANGELOG section blocks publication. No behavior change.
- No code, workflow or documentation changes.

## Capabilities

### New Capabilities
- `distribution`: how core-ops is packaged, identified and presented to outside operators, and which assets each published release carries. This includes the CI and E2E gates that produce and guard release artifacts, but not the release-governance rules or the decision to publish.

### Modified Capabilities
- `release-governance`: ADDED requirements documenting the existing release publication guards (master-push-only release job, CI-only publication, stuck-draft guard, missing-CHANGELOG-section guard). No behavior change; the asset list stays in `distribution`.

## Impact

Documentation only. The change adds `openspec/specs/distribution/spec.md` and four requirements to `openspec/specs/release-governance/spec.md` on archive. Source, workflows, README and tests are untouched.

## Release

- Intent: none
