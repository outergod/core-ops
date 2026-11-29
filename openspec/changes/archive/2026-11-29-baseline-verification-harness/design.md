# Design

## Context

Sources read:

- Spec Kit `specs/008-e2e-verification-harness/`: `spec.md`, `data-model.md`, `contracts/scenario-schema.md`, `contracts/run-result-schema.md`
- Spec Kit `specs/009-serial-console-readiness/`: `spec.md` (including Verification Guidance), `data-model.md`, `contracts/readiness-record-contract.md`
- Code:
  - `src/bin/core-ops-verify.rs`, `src/cli/verification.rs`
  - `src/core/verification_model.rs`, `src/core/verification_eval.rs`, `src/core/verification_generate.rs`
  - `src/io/libvirt.rs`, `src/io/guest.rs`, `src/io/verification_artifacts.rs`
  - the verification formatters in `src/cli/report.rs`
  - `infra/ignition/dhcp.bu.tpl`
- Tests:
  - `tests/integration/test_verification_cli.rs`, `test_verification_contracts.rs`, `test_verification_execution.rs`, `test_verification_generation.rs`, `test_verification_smoke.rs`
  - `tests/unit/test_verification_model.rs`, `test_verification_execution.rs`, `test_verification_generation.rs`, `test_verification_results.rs`
  - the unit tests in `src/cli/verification.rs`
- Fixtures in `tests/fixtures/verification/`, plus `.github/workflows/e2e-gate.yml` for the corpus invocation.

Source precedence was tests > code > later feature (009) > earlier feature (008) > docs. The spec describes current behavior only.

## Goals / Non-Goals

**Goals:**
- An accurate, testable baseline for `core-ops-verify run`, `generate`, `validate` and `validate-environment`, and for the serial-console readiness contract.
- One explicit record for every place the Spec Kit text and the code disagree.

**Non-Goals:**
- No behavior changes and no fixes for the divergences listed below.
- `--version` identity output belongs to the `distribution` capability and is not specified here. `core-ops-verify validate-environment` is specified here (D22); the E2E gate that calls it belongs to `distribution`.
- `src/core/verify.rs` (post-apply unit verification inside `core-ops apply`) belongs to `reconciliation`, despite its name.
- Release-governance rules.

## Decisions

Each decision gives what the spec says, the alternative (the other source), and why the alternative was rejected.

### D1: Scenario classes follow the code enum (FR-006)
- **Spec**: the 16 classes accepted by `VerificationScenarioClass`, including the release and distribution classes added by feature 010.
- **Alternative**: the FR-006 list, which also names dependency ordering, failure diagnosis and partial apply/recovery.
- **Why**: those three classes do not exist in code. A scenario that declares them fails to parse.

### D2: Assertion types are the seven implemented ones (FR-004)
- **Spec**: `no_pending_changes`, `output_contains`, `step_stdout_contains`, `step_exit_code_is`, `step_duration_within_ms`, `step_command_contains`, `step_command_not_contains`. Expected failure classification is the scenario-level `expected_outcome` field.
- **Alternative**: FR-004's dedicated assertions for file existence/content and managed service state.
- **Why**: no such assertion types exist. Authors express those checks as `guest_command` steps with `step_exit_code_is` or `step_stdout_contains`.

### D3: Always-collected artifacts include placeholders (FR-009)
- **Spec**: the five required `always_collect` entries always exist in the bundle, with placeholder text when nothing was captured.
- **Alternative**: FR-009's promise to preserve the scenario definition and machine definitions.
- **Why**: in code, `scenario-definition.txt` is always a placeholder line, not the scenario YAML. `console-log.txt` is real only for VM-backed runs. The machine definition survives only as `rendered-ignition.bu` and `.ign`, because `domain.json` lives in the workspace and is deleted at teardown.

### D4: Failure diagnostics as implemented (FR-010)
- **Spec**: `failure-summary.txt` always. For VM-backed failures also: guest journal, failed units, the status file, directory listings, and per-unit status and journal for units named in step output. Revision identifiers appear in the run result and the regression summary.
- **Alternative**: FR-010's "explain output".
- **Why**: the default `collect_on_failure` lists `explain-output`, `journal-excerpts` and `relevant-files`, but nothing produces those files. They never appear in the bundle.

### D5: Infrastructure failures before step execution are command errors (FR-008, SC-002)
- **Spec**: these failures exit `1` with a diagnostic and debug artifact paths on stderr, not a `verification_run` document. They include provisioning, SSH readiness after serial readiness, runtime deployment, and non-timeout SSH launch errors. `infrastructure_failure` as an outcome comes only from a failed non-core-ops step (or a non-timeout readiness state).
- **Alternative**: classify every infrastructure problem inside the run result, as FR-008 and run-result-schema.md suggest.
- **Why**: the code returns an error for these paths.

### D6: Readiness timeout is reported as `timeout`
- **Spec**: missing readiness yields outcome `timeout`. Stale and malformed records only add rejections while the harness keeps waiting, so the real backend always ends in `timed_out`. Any other non-accepted state yields `infrastructure_failure`, and only a test boundary produces one.
- **Alternative**: FR-006 of 009 allows "timeout or infrastructure-style".
- **Why**: this is the precise code behavior.

### D7: First-record-wins evidence is per console read (009 FR-010)
- **Spec**: polling stops at the first accepted record. Later valid records in that same read are kept as `duplicate_current_run` rejections, and identical repeated lines are evaluated once.
- **Alternative**: 009 FR-010 says the harness retains all later records as evidence.
- **Why**: records that appear after acceptance are never read into the evidence. They remain visible only in `console-log.txt`.

### D8: ARP fallback is opt-in (009 FR-008)
- **Spec**: fallback runs only when `CORE_OPS_VERIFY_ALLOW_ARP_FALLBACK` is truthy, and only after the readiness window expires without an accepted record. It uses `virsh domifaddr` with sources lease, agent and arp.
- **Alternative**: Spec Kit describes fallback as available during rollout.
- **Why**: the code is stricter than the Spec Kit text and is the source of truth.

### D9: Candidate generation reads only the Verification Guidance section (FR-011, FR-011a, FR-013)
- **Spec**: `generate` requires the Verification Guidance subsections and builds exactly one candidate from the first Observable Behavior, the first Invariant and the Required Scenario Classes. The candidate is rejected only as a duplicate of accepted coverage. A candidate's lack of assertions, missing claim or rationale, or unsupported profile is caught only when a scenario is loaded for execution.
- **Alternatives**:
  - FR-011a: the spec body is the canonical input and guidance is optional.
  - FR-011: contracts and system semantics are also inputs.
  - FR-013: unstable-signal and unsupported-infrastructure rejection.
- **Why**: the code does the opposite of FR-011a, makes no use of contracts, and has no unstable-signal detection.

### D10: Required Scenario Classes must be code enum names
- **Spec**: unknown class names fail `generate` and `validate`.
- **Alternative**: Spec Kit features declare free-form class names, such as 009's `guest_readiness_success`.
- **Why**: this is the code behavior. As a result, `core-ops-verify validate --spec specs/009-serial-console-readiness/spec.md` fails today.

### D11: Debug mode adds retention, not artifacts (FR-017)
- **Spec**: `--debug` changes only the mode label and environment retention, and retention also needs `retain_environment_in_debug: true`. `--verbose` is a separate flag that adds diagnostic detail.
- **Alternative**: FR-017 says debug mode retains more artifacts.
- **Why**: the artifact set is the same in every mode.

### D12: Pause-before-teardown applies only when the guest would be destroyed (FR-017b)
- **Spec**: the prompt appears only when the debug run will not retain the guest, that is, when the policy sets `retain_environment_in_debug: false`.
- **Alternative**: FR-017b describes the pause as a general debug workflow.
- **Why**: with the default policy, `--debug --pause-before-teardown` retains the guest and does not prompt. This matches the CLI test, which disables retention.

### D13: Timing still uses fixed waits (FR-018)
- **Spec**: explicit readiness, per-step timeouts and a scenario timeout.
- **Alternative**: FR-018's claim that the harness avoids arbitrary timing.
- **Why**: the code still sleeps a fixed 5 s after `virt-install` and polls every 2 s. The spec states these intervals instead of claiming full independence from timing.

### D14: Regression promotion is an annotation (FR-020a)
- **Spec**: an accepted `regression_detection` scenario gets a promotion-status artifact and a report line.
- **Alternative**: FR-020a and SC-007 describe a promotion workflow.
- **Why**: promotion itself is manual (adding the scenario and history fixture). No command performs it.

### D16: Partial collection is reachable only through a reserved entry name
- **Spec**: an `always_collect` entry is skipped (warning, `collection_status: partial`, outcome unchanged) only when it is the reserved name `force-fail-artifact`. Any other uncaptured entry gets a placeholder file; a failed bundle write is a command error.
- **Alternative**: state that any always-collected artifact that cannot be captured marks the bundle partial, as the Spec Kit text implies.
- **Why**: the collector writes placeholders for everything except that test hook. Diagnostic-capture warnings do not change `collection_status` either.

### D17: Teardown removes the guest directory, not the whole run workspace
- **Spec**: teardown destroys and undefines the domain, deletes the overlay volume, releases the IP lease, removes the remote Ignition copy (only with a VM host) and deletes `<workspace>/<guest_name>`. Rendered Butane/Ignition files and the materialized runtime stay in the run workspace.
- **Alternative**: "deletes its workspace", as the first draft of this baseline said.
- **Why**: the rendered files are written to the run workspace root and the runtime to `<workspace>/runtime`, and neither is removed.

### D18: `evidence_refs` is a fixed placeholder
- **Spec**: every assertion result carries `evidence_refs: ["artifacts/assertions/latest.json"]`, which names no file in the bundle (the results live in `assertion-results.txt`).
- **Alternative**: omit the field's value from the spec, or describe it as real evidence links.
- **Why**: the value is part of the JSON contract consumers see, and it is not a real reference.

### D19: Argument parse errors exit 2
- **Spec**: clap usage errors (unknown flags, missing values) exit `2`; harness-detected flag conflicts and all other command errors exit `1`.
- **Alternative**: "invalid arguments exit 1", as the first draft said.
- **Why**: clap's parser exits with status 2 before the harness runs.

### D20: Fixture and template paths are relative to the build source tree
- **Spec**: relative `repo_fixture`, `history_fixture` and `CORE_OPS_VERIFY_IGNITION_TEMPLATE` paths resolve against the source tree the binary was built from.
- **Alternative**: resolve against the working directory or the scenario file.
- **Why**: the code joins them onto the compile-time crate directory, so an installed binary moved away from its source tree cannot find them.

### D21: Assertions against unexecuted steps differ by type
- **Spec**: stdout, exit-code and duration assertions yield `not_evaluated` for a step that never ran; command assertions yield `failed`.
- **Alternative**: the first draft's uniform `not_evaluated`.
- **Why**: the command-assertion evaluator reports `missing step <id>` as a failure.

### D22: `validate-environment` command contract lives here (010 FR-021)
- **Spec**: `Environment identity comparison` and `Environment identity report and exit status` give the inputs (`--fixture`, required `--expected-*`, optional `--actual-*`), the comparisons, the stdout report and exit `0`/`1`, as implemented by `validate_environment` in `src/cli/verification.rs` and pinned by `tests/integration/test_verification_cli.rs::cli_validate_environment_*`.
- **Alternative**: leave the contract inside `distribution`'s E2E-gate requirements, where it was only described through the gate workflow.
- **Why**: the command is part of the `core-ops-verify` binary, and other commands of that binary are specified here. `distribution` keeps the gate wiring (which fixture, which variables, fail on non-zero) and the versioned fixture, and refers to these requirements instead of restating them. A fixture that is unreadable or misses a field is a command error (stderr diagnostic, exit `1`), not a mismatch.

### D15: Process-only and unmeasurable items
- FR-019a: authoring guidance for feature specs.
- FR-016c: v1 prioritization.
- SC-003: a 95% repeatability rate.
- These are ledger rows marked `process`, not requirements. FR-019 is mapped because the code enforces its mandatory guidance sections on `generate` and `validate` input.

## Risks / Trade-offs

- [Spec encodes known gaps, such as placeholder `scenario-definition.txt`, missing explain output and command-error infrastructure failures] → Each gap is listed above, so a follow-up change can fix the code and amend the requirement.
- [73 requirements is a large surface] → Titles are narrow, so later changes can modify single behaviors without rewriting neighbors.
- [Ownership overlap with `distribution` (the e2e gate) and `reconciliation` (`src/core/verify.rs`)] → Recorded under Non-Goals and D22.

## Constitution Check

- **10 Tests define the contract**: the baseline documents existing behavior, and every requirement cites tests or code in the ledger. **VM-scenario exemption**: no host-visible behavior changes; this change adds documentation only.
- **13 Release governance and intent**: `Intent: none`. No shipped input is touched.
