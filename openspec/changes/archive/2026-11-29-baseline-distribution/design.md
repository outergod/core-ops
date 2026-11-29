# Design

## Context

This change documents existing behavior and changes nothing; see proposal.md for why. Sources read:

- Spec Kit history: `specs/010-distribution-readiness/` (spec.md, quickstart.md, contracts/project-entrypoint-contract.md, contracts/operator-install-verify-contract.md, contracts/release-gate-contract.md), `specs/011-semver-changelog-governance/spec.md` (including its Release Classification Policy) and `specs/012-unify-ci-release/spec.md` (including clarifications and constitution alignment).
- Existing OpenSpec spec: `openspec/specs/release-governance/spec.md`.
- Code and materials: `.github/workflows/ci.yml`, `.github/workflows/e2e-gate.yml`, `build.rs`, `src/build_info.rs`, `src/cli/args.rs` (version and help wiring), `src/bin/core-ops-release.rs`, `src/cli/verification.rs` (`validate_environment`), `.cargo/config.toml`, `Cargo.toml`, `README.md`, `LICENSE`, `CODE_OF_CONDUCT.md`, `CHANGELOG.md`, `tests/fixtures/distribution/*.json`.
- Tests: `tests/integration/test_distribution_*.rs`, `tests/integration/test_release_governance_workflow.rs`, the unit tests in `src/build_info.rs` and `src/cli/args.rs`, and `tests/integration/test_verification_cli.rs::cli_validate_environment_*`.

Source precedence: tests > code > later Spec Kit feature > earlier feature > docs.

## Goals / Non-Goals

**Goals:** describe the externally observable distribution behavior: README entrypoint content, license and conduct materials, the changelog format, `--version` output, CI jobs and artifacts, the published asset set and the E2E gate. Record the existing release publication guards as ADDED requirements on `release-governance` (D19).

**Non-Goals:** release-governance rules (version derivation, intent, CHANGELOG derivation, the publish-or-skip decision). These are already in `release-governance` and are referenced, not duplicated. The semantics of `core-ops-verify` commands, including `validate-environment`, belong to `verification-harness`, and the unit file contents belong to `host-agent`.

## Decisions

### D1. Governance FRs from 011 and 012 map to `release-governance`
Rules that survived the redesign (version bump required, highest intent wins, mismatch fails, non-shipped changes pass) map to the existing requirements. Rules tied to `changes/` fragments, `release_preparation: true`, generating the CHANGELOG from fragments, and the context-dependent Release Classification Policy (workflow-only and corpus changes) are marked superseded. Alternative: restate them in `distribution`. Rejected because two capabilities would then own the same rule.

### D2. A duplicate version is skipped, not failed (012 FR-005, SC-004)
012 required the release job to fail when the tag already exists. The code skips publication when a published release exists. It fails only when a draft release exists or `gh release view` returns an unexpected state. The spec follows the code. The skip belongs to `release-governance/Master publishes a release when the version is new`, and this change's `release-governance` delta adds `Stuck draft release blocks publication` (D19). Alternative: specify 012's strict failure. Rejected because the code and `release-governance` both skip on purpose.

### D3. Credibility surface is live badges plus an artifact table (010 FR-008)
010 required static values for the latest release identity, the release-gate result and the accepted verification result. 012 FR-009 replaced these with CI, E2E-gate and latest-release badges. The README and `test_distribution_credibility.rs` implement that version. The spec follows 012 and the tests. The badges show workflow status on master, not the gate result for a specific release.

### D4. Artifact names: `x86_64`/`aarch64` in the README, `amd64`/`arm64` on assets
The README credibility table and `tests/fixtures/distribution/release-metadata.json` say `x86_64 raw binary` and similar. CI names assets `core-ops-linux-amd64`, and the generated `release-metadata.json` lists `amd64 raw binary`. The spec records both as they are, in separate requirements. Alternative: normalize the names in the spec. Rejected because the spec may not claim behavior the code does not have.

### D5. `release-metadata.json` is a workflow artifact only
CI generates it per architecture with `release_gate_status` and `accepted_verification_status` hardcoded to `passed`. It is never attached to the GitHub Release. Both architectures write the same filename, so the release job's merged download keeps only one. The spec says it is generated in the workflow artifacts, gives its fields, and makes no claim that it reflects E2E results or is published.

### D6. The release gate runs on pull requests and is not a dependency of the release job (010 FR-020, SC-002)
010 required that release candidates pass build, corpus, conformance and determinism checks before they count as ready. The E2E gate runs these on non-draft pull requests. The release job depends only on the `ci` and `build` jobs. Whether a passing E2E gate is required before merge is set in the repository ruleset, outside this repository. The spec describes the gate's triggers and checks, not a release-time dependency. SC-002 is recorded as process.

### D7. The embedded spec context still points at the frozen 010 spec
Release builds and the E2E gate set `CORE_OPS_BUILD_SPEC_CONTEXT=specs/010-distribution-readiness/spec.md`, and the gate validates conformance against that file. The spec records the path verbatim. Changing it is a behavior change for a future change, not for this baseline.

### D8. The operator convergence check is the examples' no-init plan (010 FR-018, FR-019)
The README `## First Interaction` section gives `core-ops --version` and `core-ops status` with a qualitative expected outcome; FR-018 maps to it. FR-019 asks for a state change or a convergence check with an explicit, reproducible expected outcome. The README `## Real-World Examples` section gives `core-ops plan --source-repo examples/01-caddy-whoami --host example`, and `examples/01-caddy-whoami/README.md` states the expected outcome ("exit 0; plan lists the Caddy container, the whoami container, the shared network, and the two Caddy volumes"). `test_examples_01_caddy_whoami` pins exit 0 and non-empty output against an empty quadlet directory. A plan is a dry-run convergence check, so FR-019 is mapped to `README offers a no-init plan check`. Limits recorded in the spec and ledger: no state change is shown, the listed objects are not snapshot-tested, and `examples/` is not in the release bundle, so the check needs a repository checkout. Alternative: keep FR-019 unbuilt because the check is not part of `## First Interaction`. Rejected because the FR's "or convergence check" branch is met by a published flow with an explicit outcome; making the check run from the bundle is follow-up work.

### D9. Unit files ship only inside the tarball; checksum paths carry `dist/`
010's quickstart expected `core-ops.service` and `core-ops.timer` as release artifacts. They are inside each tarball and listed in `SHA256SUMS-<arch>`, but they are not attached as standalone release assets. The checksum lines name `dist/<file>` paths, so `sha256sum -c` on a flat download directory does not find the files. The spec states which files the checksums cover, but not the line format, so that a fix does not need a RENAMED or MODIFIED requirement.

### D10. Version identity surfaces (010 FR-022, FR-023, SC-003)
`--version` and `-V` print the same build identity for all three binaries. The tree-state suffix comes from `git diff --quiet`, which sees only unstaged changes to tracked files, so staged-only or untracked changes still build as `clean`. The spec says "from `git diff`" and its scenario uses unstaged modifications. The build script reruns only when `.git/HEAD`, `.git/index` or the `CORE_OPS_*` variables change, so an incremental build after editing tracked files can keep a stale `clean`. The spec does not claim freshness of the tree state. Other diagnostic surfaces that show the version (the verification report's `Controller:` line and the status provenance) belong to `verification-harness` and `controller-state`.

### D11. Failure surfaces go to `operator-output` (010 FR-025)
FR-025 is a cross-cutting requirement for exit codes and error messages. Its only distribution test exercises the verification report. It is rerouted, not specified here.

### D12. License materials are a notice, not the full license text
`LICENSE` is a 10-line notice that names the AGPLv3+ and holds the copyright line. It does not contain the full license text. The spec claims only what is there. Only `core-ops --help` shows the license block. `core-ops-verify` and `core-ops-release` do not, so the requirement is scoped to `core-ops`.

### D13. CI runs on every pull request, not only those that target `master` (012 FR-001)
`ci.yml` declares `pull_request:` with no branch filter. The spec says every pull request, which is broader than 012's text.

### D14. Removing `release-binary.yml` is recorded as a current-state rule (012 FR-007, SC-005)
The one-time removal obligation is now the state "only the `ci.yml` release job publishes", recorded in the `release-governance` delta as `Releases are published only from the CI workflow` (D19). FR-008 (update the tests) and FR-010 (badge sequencing) were one-time workflow obligations and are recorded as process.

### D15. The README's release-model paragraph is stale and is not specified
`## Release & Verification Model` still describes `promote`, `[Unreleased]` and `changes/` fragments. This contradicts `release-governance`. The spec requires only the heading and specifies none of that paragraph, so the stale text gets no normative weight. Fixing the text is follow-up work: `README.md` is a shipped input and needs its own releasing change.

### D16. The README examples section has no automated check (017 FR-007, SC-007)
The `## Real-World Examples` section exists in `README.md` between `## First Interaction` and `## Installation (Current Phase)`, and links all five examples. No test pins the heading, its position or the links. The `test_examples_0*` suites check only that each example directory exists, carries its own `README.md` and plans. The spec records the section as it is. A README content test is follow-up work. The behavior of the examples themselves belongs to `source-layout`.

### D17. The CHANGELOG reaches back to 0.1.0, not 0.6.0
`test_distribution_history.rs` only checks that `## [0.6.0]` is present. `CHANGELOG.md` actually holds dated sections from the current version down to `## [0.1.0]`, newest first (there is no 1.x section; no 1.x tag exists). The spec follows the file and keeps `## [0.6.0]` in the scenario as the tested point.

### D18. Master-push validation is referenced, not re-specified
The `ci` job also runs `core-ops-release validate` on master pushes with `github.event.before` as base ref, after fetching that commit. The rule is `release-governance/Master validates each push as one change set`. `distribution/CI checks every pull request and master push` records only the CI wiring (which job runs it, with which base ref) so the two capabilities do not own the same rule.

### D19. Release publication belongs to `release-governance`; the asset set belongs to `distribution`
`release-governance/Master publishes a release when the version is new` already owns when a release is published, its tag, its notes source, the skip for an existing release and the no-bot-commit rule. It says only "the built release artifacts attached". The publication guards that the `release` job implements but `release-governance` did not state (master-push-only with the workflow token and the `core-ops v<version>` title, CI-only publication, the stuck-draft failure and the missing-CHANGELOG-section failure) are added to `release-governance` through this change's delta `specs/release-governance/spec.md` as `## ADDED Requirements`. They document existing behavior; nothing changes. `distribution` keeps what a release carries (`Published release assets`: the six assets and their same-run origin), how they are built and bundled, and the install and verify flow, so the artifact list lives only here. Alternative: keep the guards in `distribution`. Rejected because two capabilities would then each describe the release job's publish-or-fail decision.

### D20. The E2E gate refers to `validate-environment` instead of restating it
`E2E gate checks verification environment identity` records only the gate wiring: the declared expected values, the runner-supplied `CORE_OPS_ACTUAL_VERIFY_*` variables, the unset-variable failure, and failing on a non-zero exit. The command's inputs, comparisons, report and exit status are in `verification-harness` (`Environment identity comparison`, `Environment identity report and exit status`). `Verification environment identity is versioned` keeps the fixture contents, because the fixture is a release-gate material.

## Risks / Trade-offs

- [The spec pins literal README strings and workflow snippets, so editing the README or workflows means updating this spec too] → this is intended. The existing tests already pin the same strings.
- [Specifying hardcoded `passed` statuses (D5) could read as approval] → the design records it as a known gap. Changing it is behavior work for a future change.

## Constitution Check

- **10 Tests define the contract**: the baseline documents behavior that already exists, as pinned by the `test_distribution_*` and `test_release_governance_workflow` suites. No test changes. **VM-scenario exemption**: no host-visible behavior changes. This change only adds documentation.
- **13 Release governance and intent**: the proposal declares `- Intent: none`. No shipped input changes, so no version bump or CHANGELOG section is required.
