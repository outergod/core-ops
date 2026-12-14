# verification-harness Specification

## Purpose

The verification harness (`core-ops-verify`) runs declarative single-VM scenarios against disposable libvirt guests, classifies outcomes, retains offline-diagnosable artifact bundles, and derives candidate scenarios and coverage reports from feature specifications.

## Requirements

### Requirement: Dedicated verification entrypoint
Verification workflows SHALL be exposed only through the separate `core-ops-verify` binary, whose scenario subcommands are `run`, `generate` and `validate`. The operator-facing `core-ops` binary SHALL NOT expose any verification subcommand.

#### Scenario: Run through the dedicated binary
- **WHEN** an operator runs `core-ops-verify run --scenario <file>`
- **THEN** the scenario executes and a verification report is printed, without involving any `core-ops` subcommand

### Requirement: VM-backed execution by default
`core-ops-verify run` SHALL execute scenarios against a disposable libvirt/QEMU guest booted from a copy-on-write overlay of the configured base image, with an Ignition config rendered from a Butane template by the `butane` tool. The rendered config SHALL disable Zincati automatic updates. A hidden `--synthetic` flag SHALL switch to an internal non-VM boundary that simulates guest commands; it exists only for automated tests and is not shown in help.

#### Scenario: Default run provisions a VM
- **WHEN** `core-ops-verify run --scenario <file>` runs without `--synthetic`
- **THEN** the harness creates an overlay volume, installs the domain with `virt-install`, and runs steps over SSH against that guest

#### Scenario: Guest does not apply OS updates
- **WHEN** a newer Fedora CoreOS release is available while a scenario runs
- **THEN** the guest's Zincati does not stage or apply it, and the guest is not rebooted

#### Scenario: Synthetic flag is hidden
- **WHEN** an operator runs `core-ops-verify run --help`
- **THEN** `--synthetic` is not listed

### Requirement: Run target selection
`core-ops-verify run` SHALL require exactly one of `--scenario <file>` or `--accepted-dir <dir>`. Supplying both SHALL fail with `use either --scenario or --accepted-dir, not both`; supplying neither SHALL fail with `one of --scenario or --accepted-dir is required`. `--scenario` SHALL accept any valid scenario regardless of its `source`.

#### Scenario: Both targets given
- **WHEN** `run` is given both `--scenario` and `--accepted-dir`
- **THEN** the command exits non-zero with `use either --scenario or --accepted-dir, not both`

#### Scenario: Candidate scenario run directly
- **WHEN** `run --scenario` points at a valid scenario with `source: candidate`
- **THEN** the scenario executes like an accepted one

### Requirement: Accepted corpus runs
With `--accepted-dir`, the harness SHALL load every `*.yaml` file in the directory (other extensions are ignored), fail the command if any file is not a valid scenario, and run only scenarios with `source: accepted`, in unsorted directory-listing order. Repeated `--scenario-id <id>` options SHALL restrict the run to those IDs. If no scenario remains, the command SHALL fail with `no accepted scenarios matched the requested corpus selection`.

#### Scenario: Candidates are excluded from corpus runs
- **WHEN** the accepted directory contains one `source: accepted` and one `source: candidate` scenario
- **THEN** the run reports exactly one scenario outcome, for the accepted scenario

#### Scenario: Focused corpus rerun
- **WHEN** `run --accepted-dir <dir> --scenario-id verify-idempotent-frontend` runs
- **THEN** only that scenario executes and appears in the result

### Requirement: Run modes
Each run SHALL have a mode: `debug` when `--debug` is given, otherwise `ci` when `--ci` is given, otherwise `local`. The mode SHALL appear in the human report heading and in the JSON `mode` field. Local and CI modes SHALL run the same scenario semantics and SHALL both use the VM-backed path unless `--synthetic` is given.

#### Scenario: Debug takes precedence
- **WHEN** `run` is given both `--debug` and `--ci`
- **THEN** the run mode is `debug`

### Requirement: Run exit status
`core-ops-verify run` SHALL exit `0` when the overall outcome is `passed` and `1` for any other outcome. A command error (invalid flag combination, invalid scenario, provisioning or setup failure) SHALL exit `1` and print a diagnostic on stderr instead of a run report. Command-line parse errors (unknown flags, missing values) SHALL exit `2` with a usage message.

#### Scenario: Failed corpus scenario fails the gate
- **WHEN** a CI corpus run contains one scenario whose outcome is `assertion_failure`
- **THEN** the command exits `1`

#### Scenario: Passing run
- **WHEN** every assertion of a single-scenario run passes
- **THEN** the command exits `0`

### Requirement: Machine-readable run result
With `--json`, `run` SHALL print exactly one JSON document on stdout with `view_kind: "verification_run"`, `run_id`, `mode`, `controller_version` (the crate version), `revision_selection_basis`, `revision_under_test`, `overall_outcome`, `started_at`, `completed_at` (RFC 3339), `scenario_outcomes` and `artifacts` (`bundle_path`, `environment_retained`). Diagnostics SHALL go to stderr.

#### Scenario: JSON single-scenario run
- **WHEN** `run --scenario <file> --json` completes
- **THEN** stdout parses as one JSON object with `view_kind` `verification_run`, `revision_selection_basis` `single_scenario` and one entry in `scenario_outcomes`

### Requirement: Scenario outcome entries
Each `scenario_outcomes` entry SHALL contain `scenario_id`, `revision_under_test`, `outcome`, `failure_summary` and `assertion_results`; each assertion result SHALL contain `assertion_id`, `status` (`passed`, `failed` or `not_evaluated`), `observed_value` with escape characters removed, and `evidence_refs`, which is always the fixed placeholder `["artifacts/assertions/latest.json"]` and names no file in the bundle.

#### Scenario: Assertion observed values are plain text
- **WHEN** an assertion observes step output containing ANSI color codes
- **THEN** the JSON `observed_value` contains no escape characters

### Requirement: Corpus run revision provenance
A corpus run result SHALL set `revision_selection_basis` to `accepted_corpus`. Its top-level `revision_under_test` SHALL be the shared revision when all scenarios target the same `fixtures.revision_under_test`, and the literal `accepted-corpus` otherwise. Each scenario outcome SHALL keep its own `revision_under_test`.

#### Scenario: Mixed-revision corpus
- **WHEN** a corpus run executes scenarios targeting `demo-uat-v2` and `demo-mount-remove-v2`
- **THEN** the top-level `revision_under_test` is `accepted-corpus` and each scenario outcome names its own revision

### Requirement: Human-readable run report
Without `--json`, a single-scenario run SHALL print a report headed `Verification run <scenario_id> [<mode>]` with title, outcome, controller version, run ID, bundle path, environment state (`retained` or `torn down`), artifact collection status, failure summary, readiness, regression, promotion and failure-specific artifact lines when present, the first step with status `failed` (not `timed_out`) with command, exit code, duration and output, and any warnings.

#### Scenario: Local run report
- **WHEN** a local run of `verify-idempotent-frontend` passes
- **THEN** stdout contains `Verification run verify-idempotent-frontend [local]` and `Env:     torn down`

### Requirement: Human-readable suite report
Without `--json`, a corpus run SHALL print a report headed `Verification suite [<mode>]` with the run ID, overall outcome, aggregate revision, suite bundle path, scenario count, and one line per scenario in the form `- <scenario_id> @ <revision>: <outcome>`.

#### Scenario: Suite report lists every scenario
- **WHEN** a corpus run executes two accepted scenarios without `--json`
- **THEN** the report lists both scenarios with their revision and outcome

### Requirement: Scenario definition schema
A scenario SHALL be a YAML document with `scenario_id`, `title`, `description`, `scenario_classes`, `source` (`accepted` or `candidate`), `behavioral_claim`, `rationale`, `environment.profile`, `fixtures` (`repo_fixture`, `revision_under_test`, optional `repository_evolution`), `steps` and `assertions`, plus optional `expected_outcome` and `policy_overrides`.

#### Scenario: Minimal accepted scenario parses
- **WHEN** the harness loads `tests/fixtures/verification/scenarios/minimal-accepted.yaml`
- **THEN** it parses with profile `single-blessed-vm`, source `accepted` and class `idempotency`

### Requirement: Scenario validation
Loading a scenario SHALL fail with a validation error when `scenario_id`, `behavioral_claim`, `rationale` or `fixtures.revision_under_test` is blank, when `steps`, `assertions` or `scenario_classes` is empty, when `repository_evolution` is declared with no `revisions`, or when a step's `expected_exit_behavior` is neither `success` nor `failure`.

#### Scenario: Scenario without assertions
- **WHEN** a scenario declares steps but an empty `assertions` list
- **THEN** loading fails with `scenario must contain at least one assertion`

#### Scenario: Scenario without rationale
- **WHEN** a scenario has an empty `rationale`
- **THEN** loading fails with `rationale must be present`

#### Scenario: Unknown expected exit behavior
- **WHEN** a step declares `expected_exit_behavior: maybe`
- **THEN** loading fails with `step `<step_id>` has unsupported expected_exit_behavior `maybe``

### Requirement: Step and assertion reference validation
Scenario validation SHALL reject a `coreops_action` step without `action`, a `guest_command` or `mutate_state` step without `command`, an assertion whose `assertion_type` is not supported, and a step-targeted assertion whose `target` names no declared step.

#### Scenario: Assertion targets a missing step
- **WHEN** a `step_exit_code_is` assertion targets `init` and no step has `step_id: init`
- **THEN** loading fails with `assertion ... targets unknown step `init``

### Requirement: Supported scenario classes
`scenario_classes` SHALL accept only `convergence`, `drift_correction`, `idempotency`, `upgrade_transition`, `reboot_resilience`, `explain_apply_consistency`, `regression_detection`, `release_gate_success`, `release_gate_failure`, `verification_environment_identity`, `version_identity_visibility`, `installation_path_validation`, `operator_verification_flow`, `operator_verification_reproducibility`, `cold_start_distribution_validation` and `distribution_artifact_validation`.

#### Scenario: Unknown class rejected
- **WHEN** a scenario lists `dependency_ordering` in `scenario_classes`
- **THEN** loading fails with `invalid verification scenario yaml`

### Requirement: Single approved environment profile
`environment.profile` SHALL resolve only to `single-blessed-vm`, which defines exactly one guest on backend family `approved-libvirt`, guest image family `blessed-coreops-guest`, network policy `isolated`, and readiness check `ssh-ready`. Inline `environment.overrides` SHALL be limited to `image_version`, `readiness_checks` and `connection_profile`. No schema for multiple guests SHALL exist.

#### Scenario: Unapproved profile
- **WHEN** a scenario sets `environment.profile: multi-vm`
- **THEN** loading fails with a message that the profile must resolve to the approved v1 profile `single-blessed-vm`

### Requirement: Harness policy profiles and overrides
Timeout and artifact policy SHALL come from the `standard` profiles unless `policy_overrides` changes them. `policy_overrides.timeout_profile` and `artifact_profile` SHALL accept only `standard`.

#### Scenario: Scenario omits policy
- **WHEN** a scenario has no `policy_overrides`
- **THEN** it runs with the standard timeout and artifact policies

#### Scenario: Unknown timeout profile
- **WHEN** `policy_overrides.timeout_profile` is `fast`
- **THEN** loading fails with `policy_overrides.timeout_profile must resolve to `standard``

### Requirement: Inline policy overrides
An inline `policy_overrides.timeouts` block SHALL require `scenario_timeout` and `readiness_timeout`, and an inline `artifact_policy` SHALL require `retain_environment_in_debug` and `export_format`. Non-empty strings and lists SHALL replace the defaults, `retain_environment_in_debug` SHALL always replace the default, and `per_step_defaults` entries SHALL merge by key.

#### Scenario: Override one step default
- **WHEN** inline `timeouts` set `per_step_defaults.guest_command: 60s` and empty `scenario_timeout` and `readiness_timeout`
- **THEN** `guest_command` steps get `60s` while the other step defaults and the scenario and readiness timeouts stay standard

### Requirement: Standard timeout policy
The standard timeout policy SHALL set the scenario timeout to `1200s`, the readiness timeout to `180s`, and per-step timeouts of `300s` for `boot`, `coreops_action` and `reboot` and `180s` for `wait_ready`, `guest_command` and `mutate_state`. A step's `timeout_override` SHALL replace its default. Timeout values SHALL be whole seconds, optionally suffixed with `s`.

#### Scenario: Step timeout override
- **WHEN** a `coreops_action` step sets `timeout_override: 30s`
- **THEN** that step runs with a 30-second limit while other `coreops_action` steps keep `300s`

### Requirement: Required always-collected artifacts
The effective artifact policy SHALL list `scenario-definition`, `harness-log`, `console-log`, `coreops-output` and `assertion-results` in `always_collect`; a scenario whose policy omits any of them SHALL fail validation. The standard policy SHALL also set `retain_environment_in_debug: true` and `export_format: directory`.

#### Scenario: Override drops a required artifact
- **WHEN** a scenario's `policy_overrides.artifact_policy.always_collect` omits `harness-log`
- **THEN** loading fails with `artifact policy missing required always_collect entry `harness-log``

### Requirement: Supported step types
Steps SHALL use one of `boot`, `wait_ready`, `coreops_action`, `guest_command`, `mutate_state` or `reboot`, with `target` `guest` or `harness`. The legacy spellings `run_coreops`, `run_guest_command` and the field `command_or_action` SHALL be accepted as aliases. Steps SHALL run in declared order.

#### Scenario: Legacy step type alias
- **WHEN** a step declares `step_type: run_guest_command` with a `command`
- **THEN** it runs as a `guest_command` step

### Requirement: Boot and wait_ready steps
The harness SHALL provision the guest and acquire readiness before the first step runs, so a `boot` step SHALL record success without further action. A `wait_ready` step SHALL probe the VM guest over SSH until two consecutive probes succeed within the step timeout, and SHALL be marked `timed_out` otherwise.

#### Scenario: Boot step after provisioning
- **WHEN** a scenario's first step is `step_type: boot`
- **THEN** the step passes with `booted <guest>` once the guest is ready

### Requirement: Structured core-ops actions
A `coreops_action` step SHALL render its `action` (`init`, `plan`, `apply`, `explain`, `status` or `agent`) into a `sudo <core-ops> <action>` command. `init` SHALL pass the repository (`fixture` meaning the materialized fixture), the revision and `--force` when set. `plan`, `apply`, `explain` and `agent` SHALL pass `--host` when set and `--quadlet-dir /etc/containers/systemd/core-ops --systemd-unit-dir /etc/systemd/system`. `status` SHALL take no arguments.

#### Scenario: Init from fixture
- **WHEN** an `init` action declares `repository_source: fixture` and `revision: demo-uat-v2`
- **THEN** the guest runs `sudo <core-ops> init <fixture repo URL> demo-uat-v2`

### Requirement: Action output interface selection
For `plan`, `apply` and `explain` actions, `mode: json` or `output_contract: machine-readable` SHALL add `--json`. `mode: verbose` SHALL add `--verbose` for `plan` and `apply` only. `mode: humane` SHALL add no flag. `explain` SHALL pass the optional `object` as its argument.

#### Scenario: Machine-readable plan
- **WHEN** a `plan` action declares `mode: json`
- **THEN** the rendered command contains `--json` exactly once

### Requirement: Guest command steps
`guest_command` and `mutate_state` steps SHALL run their `command` string verbatim over SSH on the guest, with host-key checking disabled (`StrictHostKeyChecking=no`, `UserKnownHostsFile=/dev/null`). A step SHALL pass when the command exits `0` and fail otherwise. Exit code, stdout, stderr and duration SHALL be recorded for each step. An SSH launch error that is not a timeout SHALL abort the run as a command error.

#### Scenario: Guest command fails
- **WHEN** a `guest_command` step's command exits `2`
- **THEN** the step status is `failed` with exit code `2` recorded

### Requirement: Reboot step semantics
A `reboot` step SHALL run its `command`, defaulting to `sudo systemctl reboot`. It SHALL pass on exit `0`, or on exit `255` when the output contains an SSH disconnect marker (`connection closed`, `closed by remote host`, `shared connection to ` or `client_loop: send disconnect`). Any other exit code SHALL fail the step. The step SHALL NOT wait for the guest to come back; only a later `wait_ready` step waits for SSH readiness.

#### Scenario: Disconnect during reboot
- **WHEN** the reboot command exits `255` with `Connection to host closed by remote host`
- **THEN** the reboot step passes

#### Scenario: Generic SSH failure during reboot
- **WHEN** the reboot command exits `255` without a disconnect marker
- **THEN** the reboot step fails

### Requirement: Output assertions
`no_pending_changes` SHALL pass when any step's stdout, with ANSI escapes removed, contains `no managed changes`, or contains both `unchanged` and `Outcome: converged`. `output_contains` SHALL pass when any step's stdout contains `expected_state`. These assertions SHALL NOT depend on a target step.

#### Scenario: Converged reapply
- **WHEN** a reapply step prints an apply report with `unchanged` objects and `Outcome: converged`
- **THEN** the `no_pending_changes` assertion passes

### Requirement: Step-targeted assertions
`step_stdout_contains` SHALL compare the target step's stdout with `expected_state`; `step_exit_code_is` its exit code with the integer `expected_state`; `step_duration_within_ms` SHALL pass when its duration is at most `expected_state` milliseconds; `step_command_contains` and `step_command_not_contains` SHALL test its rendered command.

#### Scenario: Timing guardrail
- **WHEN** a `step_duration_within_ms` assertion with `expected_state: "60000"` targets a step that took 1200 ms
- **THEN** the assertion passes

#### Scenario: Command surface check
- **WHEN** a `step_command_contains` assertion expects `--json` on a `plan` step rendered with `mode: json`
- **THEN** the assertion passes

### Requirement: Unexecuted assertion targets
If an assertion's target step never ran, `step_stdout_contains`, `step_exit_code_is` and `step_duration_within_ms` SHALL yield `not_evaluated`, while `step_command_contains` and `step_command_not_contains` SHALL yield `failed`. A non-numeric `expected_state` for `step_exit_code_is` or `step_duration_within_ms` SHALL fail the command with a validation error.

#### Scenario: Target step skipped after timeout
- **WHEN** a step times out before the step targeted by a `step_exit_code_is` assertion runs
- **THEN** that assertion is `not_evaluated`

### Requirement: Scenario outcome classification
A scenario outcome SHALL be `timeout` if any step timed out; otherwise `assertion_failure` if a `coreops_action` step failed; otherwise `infrastructure_failure` if any other step failed; otherwise `timeout` if an assertion timed out, `assertion_failure` if an assertion failed, `passed` if all passed, and `harness_error` if any assertion was not evaluated.

#### Scenario: Failed core-ops action
- **WHEN** a `coreops_action` step exits non-zero and every assertion passes
- **THEN** the scenario outcome is `assertion_failure`

#### Scenario: Failed guest command
- **WHEN** a `guest_command` step exits non-zero
- **THEN** the scenario outcome is `infrastructure_failure`

### Requirement: Expected outcome contract
When a scenario declares `expected_outcome`, an observed outcome equal to it SHALL be reported as `passed` (with a warning when it is not `passed`) unless an assertion failed, in which case the outcome SHALL be `assertion_failure`. An observed outcome different from it SHALL be reported as `assertion_failure` naming both outcomes.

#### Scenario: Expected infrastructure failure
- **WHEN** a scenario with `expected_outcome: infrastructure_failure` has a failing guest command and passing assertions
- **THEN** the scenario outcome is `passed` with a warning that the expected outcome was observed as designed

### Requirement: Corpus outcome precedence
The overall outcome of a corpus run SHALL be `passed` only when every scenario passed; otherwise it SHALL be the first of `infrastructure_failure`, `timeout`, `harness_error` and `assertion_failure` present among scenario outcomes, independent of scenario order.

#### Scenario: Mixed failures
- **WHEN** one scenario ends in `assertion_failure` and another in `timeout`
- **THEN** the overall outcome is `timeout`

### Requirement: Step and scenario timeout enforcement
A guest command or reboot that exceeds its step's effective timeout SHALL be killed and the step marked `timed_out`; a `wait_ready` step SHALL be marked `timed_out` when its deadline passes without readiness. After each step, if the time since the first step started exceeds the scenario timeout, that step SHALL be marked `timed_out`; running steps are not interrupted. Execution SHALL stop at the first timed-out step.

#### Scenario: Scenario timeout exceeded
- **WHEN** cumulative step time exceeds the scenario's `scenario_timeout`
- **THEN** the current step is `timed_out`, later steps do not run, and the outcome is `timeout`

### Requirement: Repository evolution fixtures
For VM-backed runs with `fixtures.repository_evolution.history_fixture` set, the harness SHALL build a fresh Git repository with one commit per entry of `revisions`, in order, from the directory `<history_fixture>/<revision>`, tagging each commit with the revision name. A missing revision directory SHALL fail the command. Otherwise the harness SHALL copy `repo_fixture` as-is. A missing fixture SHALL fail the command.

#### Scenario: Two-revision history
- **WHEN** a scenario lists revisions `demo-uat-v1` and `demo-uat-v2`
- **THEN** the guest receives a repository with tags `demo-uat-v1` and `demo-uat-v2` on successive commits

### Requirement: Guest runtime deployment
Before running steps on a VM guest, the harness SHALL wait for SSH readiness (two consecutive successful probes within the readiness timeout), copy the `core-ops` binary to `/var/tmp/core-ops-verify/<run_id>/bin/core-ops` (made executable) and the materialized repository to `/var/tmp/core-ops-verify/<run_id>/repo/repo`, which `init` actions receive as the URL `file:///var/tmp/core-ops-verify/<run_id>/repo/repo`. Synthetic runs SHALL deploy nothing and pass `repo_fixture` unchanged.

#### Scenario: Guest receives runtime
- **WHEN** a VM-backed scenario starts its first step
- **THEN** the guest has the controller binary and the fixture repository under `/var/tmp/core-ops-verify/<run_id>/`

### Requirement: Build-tree-relative fixture paths
Relative `repo_fixture` and `history_fixture` paths, and a relative `CORE_OPS_VERIFY_IGNITION_TEMPLATE`, SHALL resolve against the source tree that `core-ops-verify` was built from, not against the current working directory.

#### Scenario: Run from another directory
- **WHEN** `core-ops-verify run` is started outside the repository with a scenario whose `history_fixture` is `tests/fixtures/verification/repos/frontend-history`
- **THEN** the harness reads the history fixture from the build source tree

### Requirement: Controller binary resolution
The harness SHALL use the `core-ops` binary named by `CORE_OPS_VERIFY_CORE_OPS_BIN` when that path exists, otherwise a `core-ops` binary next to `core-ops-verify`, and otherwise fail with `unable to locate core-ops binary for VM-backed verification`. When `patchelf` reports an ELF interpreter under `/nix/`, a copy of the binary SHALL be patched to interpreter `/lib64/ld-linux-x86-64.so.2` and rpath `/lib64:/usr/lib64` before copying; without `patchelf` the binary SHALL be copied unchanged.

#### Scenario: Binary not found
- **WHEN** neither `CORE_OPS_VERIFY_CORE_OPS_BIN` nor a sibling `core-ops` exists
- **THEN** the run fails before executing steps with a message to build it first or set `CORE_OPS_VERIFY_CORE_OPS_BIN`

### Requirement: Run identity and workspaces
Each single-scenario run SHALL get the ID `run-<unix-nanos>-<scenario_id>`; a corpus run SHALL get `run-<unix-nanos>-accepted-corpus` and give each scenario `<corpus run id>-<scenario_id>`. Each run SHALL use its own workspace under `--workspace-root` (default `<tmp>/core-ops-verification`) and its own artifact directory under `--artifacts-dir` (default `<tmp>/core-ops-verification-artifacts`).

#### Scenario: Unique corpus scenario workspaces
- **WHEN** a corpus run executes two scenarios
- **THEN** each scenario uses a distinct workspace and artifact directory named after its scenario run ID

### Requirement: Deterministic guest resource naming
The libvirt domain SHALL be named `<guest_name>-<scenario_id>-<run suffix>` with characters other than ASCII alphanumerics and `-` replaced by `-`; its overlay volume SHALL be `<domain>.qcow2` and its serial log `<console log dir>/<domain>.serial.log`.

#### Scenario: Domain name derived from run
- **WHEN** scenario `verify-idempotent-frontend` runs with guest `primary`
- **THEN** the domain name starts with `primary-verify-idempotent-frontend-` followed by the sanitized run ID

### Requirement: Artifact bundle
Every completed run SHALL write a bundle at `<artifacts root>/<run id>/artifacts/` containing `manifest.json` (bundle path, manifest entries, always-collected and failure-specific entry names, `environment_retained`, `collection_status`), `harness-log.txt`, `coreops-output.txt`, `assertion-results.txt` (JSON), and a `<name>.txt` file for every `always_collect` entry, with placeholder text when nothing was captured.

#### Scenario: Passing run bundle
- **WHEN** an accepted scenario run passes
- **THEN** the bundle contains `manifest.json` and the five always-collected entries

### Requirement: Execution log artifacts
`harness-log.txt` SHALL record every executed step's ID, status, exit code (`-1` when none), command, stdout and stderr. `coreops-output.txt` SHALL record the same for steps whose command contains `core-ops`. `assertion-results.txt` SHALL hold the assertion results as pretty-printed JSON.

#### Scenario: Core-ops output captured
- **WHEN** a run executes an `apply` action step
- **THEN** `coreops-output.txt` contains that step's ID, rendered command and stdout

### Requirement: Partial artifact collection
When an `always_collect` entry is skipped, the harness SHALL record the warning `artifact collection skipped <name>`, list the entry in the manifest without writing it, mark `collection_status` as `partial`, and keep the scenario's primary outcome unchanged. The only entry the harness skips is the reserved name `force-fail-artifact`; any other uncaptured entry gets a placeholder file, and a failure to write a bundle file SHALL fail the command.

#### Scenario: Skipped artifact does not change outcome
- **WHEN** a passing scenario's artifact policy adds `force-fail-artifact` to `always_collect`
- **THEN** the outcome stays `passed`, the report shows `Artifacts: partial`, and a warning is listed

### Requirement: VM guest debug artifacts
For VM-backed runs, the bundle SHALL include `console-log.txt` (guest serial console), `qemu-launch-log.txt` (`/var/log/libvirt/qemu/<domain>.log`), `rendered-ignition.bu`, `rendered-ignition.ign` and, in static network mode, `static-network-config.txt`. Logs SHALL be read on the VM host over SSH when one is configured. A log that cannot be read SHALL be written as text stating that it was unavailable and why.

#### Scenario: Serial log unreadable
- **WHEN** the serial console log cannot be fetched from the VM host
- **THEN** `console-log.txt` states that the guest serial console log was unavailable during debug artifact collection, with the error

### Requirement: Failure diagnostics
For a run whose reported outcome is not `passed`, the bundle SHALL include `failure-summary.txt` (scenario, outcome, summary, first non-passed step, non-passed assertions). When a VM-backed run's observed outcome, before `expected_outcome` applies, is not `passed`, the harness SHALL also capture the guest boot journal, failed units, `/var/lib/core-ops/status.json`, Quadlet and systemd unit directory listings, and status and journal for units named in step output.

#### Scenario: VM-backed behavioral failure
- **WHEN** a VM-backed scenario ends in `assertion_failure`
- **THEN** the bundle contains `failure-summary.txt`, `guest-journal.txt`, `systemctl-failed.txt` and `coreops-status.json`

#### Scenario: Diagnostic capture fails
- **WHEN** capturing guest failure diagnostics fails
- **THEN** a warning is recorded and the outcome is unchanged

### Requirement: Early failure diagnostics
When guest provisioning fails, the command error SHALL list the debug artifact directory and the rendered Butane and Ignition paths, and if overlay creation or `virt-install` failed, the partial domain, volume, Ignition copy and IP lease SHALL be removed. When readiness acquisition or runtime setup of a VM guest fails with an error, the message SHALL also list the console log and static network config paths, and the guest SHALL be torn down unless the environment is retained.

#### Scenario: Setup failure
- **WHEN** copying the controller binary to the guest fails
- **THEN** the command exits `1`, stderr lists the debug artifact paths, and the guest is destroyed

### Requirement: Corpus bundle index
A corpus run SHALL write `scenario-bundles.json` in its suite artifact directory, listing for each scenario its `scenario_id`, `revision_under_test`, `bundle_path` and `outcome`; the JSON `artifacts.bundle_path` SHALL point to that directory and `environment_retained` SHALL be true if any scenario retained its environment.

#### Scenario: Index lists scenario bundles
- **WHEN** a corpus run of one accepted scenario completes
- **THEN** `scenario-bundles.json` lists that scenario with its revision and bundle path

### Requirement: Regression scenario annotations
A scenario with `repository_evolution` SHALL produce `regression-summary.txt` with its revision under test, revision sequence, history fixture, states and transition expectations, shown as a `Regression:` report line. An accepted scenario classed `regression_detection` SHALL produce `promotion-status.txt`, shown as a `Promotion:` line.

#### Scenario: Promoted regression scenario
- **WHEN** an accepted `regression_detection` scenario with revisions `v1` and `v2` runs
- **THEN** the report shows `Regression: v1 -> v2` and `Promotion: accepted permanent regression scenario derived from a bug reproduction`

### Requirement: Default environment teardown
After artifact collection, the harness SHALL destroy and undefine the guest domain, delete its overlay volume, release its IP lease, remove the Ignition copy on a remote VM host, and delete the guest's `<workspace>/<guest_name>` directory, for passing and failing runs alike, unless the environment is retained. The rest of the run workspace, including rendered Butane and Ignition files, SHALL remain.

#### Scenario: Local failing run
- **WHEN** a local-mode run ends in `assertion_failure`
- **THEN** the guest is torn down and the report shows `Env:     torn down`

### Requirement: Debug environment retention
The guest SHALL be retained after artifact collection only when the run mode is `debug` and the effective artifact policy has `retain_environment_in_debug: true` (the default). Retention SHALL be reported as `Env:     retained` and as `environment_retained: true`.

#### Scenario: Debug run retains guest
- **WHEN** a run uses `--debug` with the standard artifact policy
- **THEN** the guest is not destroyed and the report shows `Env:     retained`

### Requirement: Pause before teardown
`--pause-before-teardown` SHALL require `--debug`, SHALL be rejected with `--ci` and with `--accepted-dir`. When the guest is not retained, the harness SHALL print a prompt naming the artifact directory and `Press Enter to continue teardown` on stderr after artifact collection, and wait for a line on stdin before tearing down.

#### Scenario: Pause without debug
- **WHEN** `run --pause-before-teardown` is given without `--debug`
- **THEN** the command exits non-zero with `--pause-before-teardown requires --debug`

#### Scenario: Interactive pause
- **WHEN** a debug run with `retain_environment_in_debug: false` uses `--pause-before-teardown`
- **THEN** the harness prompts on stderr and tears the guest down after Enter

### Requirement: Verbose run context
`run --verbose` (`-v`) SHALL print to stderr, before execution, the scenario, run ID, whether the run is VM-backed, network mode, libvirt URI, VM host, SSH and SCP binaries, environment profile, guest name, image version and timeouts, and, after readiness, the assigned IP and readiness source and status.

#### Scenario: Verbose JSON run
- **WHEN** `run --json --verbose` is used
- **THEN** stdout holds only the JSON document and the runtime context appears on stderr

### Requirement: Libvirt environment configuration
The VM backend SHALL read `CORE_OPS_VERIFY_VM_HOST`, `_LIBVIRT_URI` (default `qemu:///system`, or `qemu+ssh://core@<host>/system` with a VM host), `_SSH_USER` (`core`), `_BRIDGE` (`br0`), `_POOL` (`default`), `_BASE_IMAGE`, `_IGNITION_DIR`, `_CONSOLE_LOG_DIR`, `_DISK_SIZE` (`10G`), `_IGNITION_TEMPLATE`, `_NETWORK_MODE` (`dhcp`) and `_SSH_PUBLIC_KEY_FILE` (default `~/.ssh/id_ed25519.pub`).

#### Scenario: Remote VM host
- **WHEN** `CORE_OPS_VERIFY_VM_HOST=ulthar` is set and `CORE_OPS_VERIFY_LIBVIRT_URI` is not
- **THEN** the harness connects to `qemu+ssh://core@ulthar/system` and copies the Ignition config to that host

### Requirement: Libvirt path defaults
Unless overridden, the VM backend SHALL use base image `/var/lib/libvirt/images/fcos-base.qcow2`, Ignition directory `/var/lib/libvirt/ignition`, console log directory `/var/lib/libvirt/console`, IP lease root `/tmp/core-ops-verify-ip-leases`, and Ignition template `infra/ignition/dhcp.bu.tpl`, or `infra/ignition/static-ip.bu.tpl` in static network mode. Guests SHALL get 2048 MiB of memory and 2 vCPUs.

#### Scenario: Static mode template
- **WHEN** `CORE_OPS_VERIFY_NETWORK_MODE=static` is set and `CORE_OPS_VERIFY_IGNITION_TEMPLATE` is not
- **THEN** the guest Ignition is rendered from `infra/ignition/static-ip.bu.tpl`

### Requirement: Static guest network mode
With `CORE_OPS_VERIFY_NETWORK_MODE=static`, the harness SHALL require `CORE_OPS_VERIFY_INTERFACE`, `_SUBNET_CIDR`, `_GATEWAY` and `_IP_POOL` (`start-end`), allocate the first free address by creating a lease file under `CORE_OPS_VERIFY_LEASE_ROOT`, use `CORE_OPS_VERIFY_DNS` or the gateway for DNS, and fail with `no free verification IPs available` when the pool is exhausted.

#### Scenario: Missing gateway
- **WHEN** static mode is selected without `CORE_OPS_VERIFY_GATEWAY`
- **THEN** the run fails with `CORE_OPS_VERIFY_GATEWAY is required for static verification network mode`

### Requirement: Verification Guidance input
`generate` and `validate` SHALL read `--spec <file>` and require a `## Verification Guidance` (or `## Verification Inputs`) section with at least one bullet under each of `### Observable Behaviors`, `### Invariants`, `### Idempotency Expectations`, `### Failure Modes` and `### Upgrade Considerations`. Each bullet under `### Required Scenario Classes` SHALL be a supported scenario class name.

#### Scenario: Spec without guidance
- **WHEN** `generate --spec` points at a spec with no Verification Guidance section
- **THEN** the command fails with `feature spec must include a Verification Guidance section`

#### Scenario: Unsupported required class
- **WHEN** the Required Scenario Classes list contains `guest_readiness_success`
- **THEN** the command fails with `unsupported required scenario class `guest_readiness_success``

### Requirement: Candidate scenario generation
`core-ops-verify generate --spec <file> --accepted-dir <dir>` SHALL produce one candidate scenario with `source: candidate` whose `behavioral_claim` is the first Observable Behavior, whose `rationale` is the first Invariant, and whose `scenario_classes` are the Required Scenario Classes. Generation SHALL fail when no Required Scenario Class is listed.

#### Scenario: Reviewable candidate
- **WHEN** `generate` runs on a spec with complete Verification Guidance
- **THEN** it prints a candidate with a behavioral claim, rationale, scenario classes, one assertion and `review_status: needs_review`

### Requirement: Candidate scenario skeleton
A generated candidate SHALL have `scenario_id` and `candidate_id` `candidate-<slug of the claim>`, a `boot` step, one `coreops_action` step and one assertion chosen by the first required class, and placeholder fixtures `fixtures/repos/generated` at revision `candidate-revision`.

#### Scenario: Idempotency candidate
- **WHEN** the first required class is `idempotency`
- **THEN** the candidate's action is `apply` and its assertion type is `no_pending_changes`

### Requirement: Candidates remain advisory
Generated candidates SHALL be written as a wrapper with `candidate_id`, `proposed_definition` (a scenario with `source: candidate`), `generation_inputs`, `validation_findings` and `review_status` (`needs_review` or `rejected`). No command SHALL accept a candidate; a person SHALL extract the definition, set `source: accepted` and add it to the corpus.

#### Scenario: Candidate-source scenario in gating corpus
- **WHEN** a scenario file with `source: candidate` sits in the accepted directory
- **THEN** a corpus run does not execute it

#### Scenario: Unextracted candidate wrapper in gating corpus
- **WHEN** a generated candidate wrapper file is copied unchanged into the accepted directory
- **THEN** the corpus run fails because the file is not a valid scenario

### Requirement: Duplicate candidate rejection
A generated candidate SHALL be marked `rejected` with the finding `duplicate accepted coverage for normalized behavioral claim` when an accepted scenario has the same behavioral claim after lowercasing and collapsing non-alphanumerics, and shares a scenario class. `generate` SHALL exit `1` when any candidate is rejected.

#### Scenario: Reworded duplicate
- **WHEN** the spec's first Observable Behavior differs from an accepted scenario's claim only in case and punctuation and the classes overlap
- **THEN** the candidate is `rejected` and `generate` exits `1`

### Requirement: Candidate output
`generate` SHALL print each candidate as YAML followed by the coverage report on stdout. With `--output-dir <dir>`, it SHALL also create the directory and write each candidate to `<candidate_id>.yaml`.

#### Scenario: Write candidates to a directory
- **WHEN** `generate` runs with `--output-dir out/`
- **THEN** `out/<candidate_id>.yaml` contains the printed candidate

### Requirement: Scenario-class coverage report
`core-ops-verify validate --spec <file> --accepted-dir <dir>` SHALL print the spec path, corpus path, accepted count and a coverage report of required, covered and missing classes, where covered means present in any accepted scenario. It SHALL exit `0` when no required class is missing and `1` otherwise.

#### Scenario: Missing coverage
- **WHEN** the spec requires `reboot_resilience` and no accepted scenario has that class
- **THEN** the report lists `reboot_resilience` as missing and the command exits `1`

### Requirement: Environment identity comparison
`core-ops-verify validate-environment` SHALL record a mismatch when the `--fixture` contract's `environment_name` or `version_marker` differs from the required `--expected-name` or `--expected-version` or the optional `--actual-name` or `--actual-version`, or its `runner_definition_ref` or `system_class` differs from the optional `--actual-runner-ref` or `--actual-system-class`. Blank `runner_definition_ref`, `system_class`, `reproducibility_notes` or `drift_detection_basis` SHALL also mismatch.

#### Scenario: Workflow declares a different version
- **WHEN** the fixture has `version_marker` `2026-04-fcos` and `--expected-version 2026-05-fcos` is given
- **THEN** the mismatch `version_marker fixture=`2026-04-fcos` workflow=`2026-05-fcos`` is recorded

#### Scenario: Runner reports a different runner definition
- **WHEN** the fixture has `runner_definition_ref` `self-hosted-fcos-runner-v1` and `--actual-runner-ref self-hosted-fcos-runner-v2` is given
- **THEN** the mismatch `runner_definition_ref fixture=`self-hosted-fcos-runner-v1` runtime=`self-hosted-fcos-runner-v2`` is recorded

#### Scenario: Actual values omitted
- **WHEN** only `--fixture`, `--expected-name` and `--expected-version` are given, the expected values match and no fixture field is blank
- **THEN** no runtime comparison is made and no mismatch is recorded

### Requirement: Environment identity report and exit status
`validate-environment` SHALL print to stdout a report headed `Verification Environment Identity` with the fixture path, the fixture's environment name, system class, runner ref and version marker, the expected values and each supplied actual value. With no mismatch it SHALL end with `Result: workflow and runtime environment identity match the maintained contract` and exit `0`; otherwise it SHALL list the mismatches under `Mismatches` and exit `1`.

#### Scenario: Matching identity
- **WHEN** the fixture matches all expected and actual values
- **THEN** stdout contains `Verification Environment Identity` and `Result: workflow and runtime environment identity match the maintained contract`, and the command exits `0`

#### Scenario: Drifted identity
- **WHEN** any mismatch is recorded
- **THEN** stdout lists each mismatch under `Mismatches`, ends with `Result: workflow or runtime environment identity does not match the maintained contract`, and the command exits `1`

#### Scenario: Unreadable fixture
- **WHEN** the `--fixture` file cannot be read or is not a JSON object with all six identity fields
- **THEN** the command prints no report, writes a diagnostic naming the fixture path to stderr and exits `1`

### Requirement: Guest readiness emitter
For each VM guest, the default Ignition templates SHALL install `/usr/local/bin/core-ops-verify-ready` and an enabled oneshot `core-ops-verify-ready.service` (after `network-online.target`) that prints one line to the journal and serial console: `CORE_OPS_VERIFY_READY ` followed by JSON with `run_id`, `token`, `ip` (first global non-loopback IPv4), `hostname` and `ts`. With no such address the script SHALL exit `1` without printing a record.

#### Scenario: Guest publishes readiness
- **WHEN** a VM guest reaches network-online
- **THEN** its serial console shows a `CORE_OPS_VERIFY_READY {"run_id":...,"token":...,"ip":...}` line

### Requirement: Serial-console readiness is primary
For VM-backed runs, the harness SHALL determine guest readiness and address from readiness records found on the guest serial console log, before any other discovery method. A record SHALL be the text after the first `CORE_OPS_VERIFY_READY ` on a line, parsed as JSON with required `run_id`, `token` and `ip` and optional `hostname` and `ts`.

#### Scenario: Prefixed console line
- **WHEN** the console line carries a kernel or systemd prefix before `CORE_OPS_VERIFY_READY {...}`
- **THEN** the record is parsed from the text after the marker

### Requirement: Readiness run identity binding
Each VM run SHALL generate a fresh token and bind readiness to the run's `run_id` and token. A record whose `run_id` or `token` differs SHALL be rejected as `stale` with `readiness record does not match the current run identity` and SHALL NOT unblock the run.

#### Scenario: Record from a previous run
- **WHEN** the console contains a record with `run_id: run-previous` followed by one for the current run
- **THEN** the first is rejected as `stale` and the current-run record is accepted

### Requirement: Malformed readiness rejection
A marker line whose payload is not valid JSON or lacks a required field SHALL be rejected as `malformed`. A record whose `ip` is not an IPv4 address, or is `0.0.0.0` or multicast, SHALL be rejected as `malformed` with `readiness record does not contain a usable IPv4 address`. Rejected records SHALL NOT make the guest ready.

#### Scenario: Record missing IP
- **WHEN** a current-run marker line has no `ip` field
- **THEN** it is rejected as `malformed` and the harness keeps waiting

### Requirement: First valid readiness record wins
The harness SHALL accept the first valid current-run record and stop polling. Further valid current-run records in the same console read SHALL be rejected as `duplicate_current_run` and kept as evidence; identical repeated lines SHALL be evaluated once. The accepted record SHALL NOT change for the rest of the run.

#### Scenario: Two valid records
- **WHEN** a console read contains two valid current-run records with different IPs
- **THEN** the first record's IP is used and the second is recorded as `duplicate_current_run`

### Requirement: Readiness address authority
The `ip` of the accepted readiness record SHALL become the guest address for all later SSH, SCP and guest command work in the run, as `<ssh user>@<ip>`.

#### Scenario: Accepted address used for steps
- **WHEN** the accepted record reports `ip` `192.0.2.30`
- **THEN** guest steps connect to `core@192.0.2.30`

### Requirement: Bounded readiness window
The harness SHALL poll the serial console log about every 2 seconds until a valid record is accepted or the effective `readiness_timeout` elapses. Console read errors SHALL be retried within the window; when the final read failed, its error SHALL be included in the failure summary. Undecodable console bytes SHALL NOT prevent parsing of later lines.

#### Scenario: Console not yet readable
- **WHEN** the console log is missing at first and a valid record appears 100 ms later
- **THEN** the record is accepted within the window

### Requirement: Readiness failure outcome
When no record is accepted and no fallback is used, the run SHALL end without executing scenario steps, with outcome `timeout`, a single `wait_ready` step result whose command is `serial-console readiness`, and a failure summary stating that no valid record was accepted before the readiness deadline. Other non-accepted readiness states SHALL yield `infrastructure_failure`. `expected_outcome` SHALL NOT be applied to readiness failures.

#### Scenario: Readiness never arrives
- **WHEN** no valid current-run record appears before `readiness_timeout`
- **THEN** the outcome is `timeout`, not `assertion_failure`, and no scenario step runs

### Requirement: Opt-in ARP fallback
Only when `CORE_OPS_VERIFY_ALLOW_ARP_FALLBACK` is `1`, `true`, `yes` or `on` and no record was accepted within the readiness window, the harness SHALL discover the guest IP via `virsh domifaddr` (sources `lease`, `agent`, `arp`), proceed, and record readiness source `arp-fallback` with status `fallback_used`. If no address is found after about 120 polling rounds 2 seconds apart, the command SHALL fail. A valid record SHALL always take precedence.

#### Scenario: Valid record with fallback enabled
- **WHEN** fallback is enabled and the console holds a valid current-run record
- **THEN** readiness source is `serial-console` with status `accepted`

### Requirement: Readiness evidence reporting
Every run whose readiness acquisition completes SHALL write `readiness-evidence.json` with `source` (`serial-console`, `arp-fallback` or `synthetic`), `accepted_record`, `rejected_records` (`kind`, `summary`, `raw_line`), `final_status` and `failure_summary`. The human report SHALL show `Readiness: <status> via <source>`, the readiness IPv4 and the rejection count. Single-scenario JSON SHALL include it as `readiness_evidence` in the scenario outcome entry; corpus JSON SHALL omit it.

#### Scenario: Rejections visible to operators
- **WHEN** readiness is accepted after one stale and one malformed record
- **THEN** `readiness-evidence.json` lists both rejections and the report shows `Readiness Rejections: 2`

### Requirement: Guest command output does not stall steps
The harness SHALL read a guest command's stdout and stderr while the command runs, so the amount of output does not delay the step's completion. A command that does not exit SHALL still be killed at its timeout.

#### Scenario: Large output
- **WHEN** a `guest_command` step prints 1 MiB and exits `0` within its timeout
- **THEN** the step passes and its full stdout is recorded

### Requirement: Adoption in actions
A `plan` or `apply` action that sets `adopt: true` SHALL also pass `--adopt`.

#### Scenario: Apply with adoption
- **WHEN** an `apply` action declares `host: test-vm` and `adopt: true`
- **THEN** the guest runs `sudo <core-ops> apply --host test-vm --quadlet-dir /etc/containers/systemd/core-ops --systemd-unit-dir /etc/systemd/system --adopt`

### Requirement: Expected step failure
A `guest_command`, `mutate_state` or `coreops_action` step that declares `expected_exit_behavior: failure` SHALL pass when its command exits non-zero and fail when it exits `0`. `expected_exit_behavior: success` is the default.

#### Scenario: Expected failure
- **WHEN** a `coreops_action` step declares `expected_exit_behavior: failure` and its command exits `1`
- **THEN** the step status is `passed` with exit code `1` recorded
