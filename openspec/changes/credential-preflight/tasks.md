# Tasks

## 1. Extraction

- [ ] 1.1 Add a pure function in `src/core/unit.rs` that returns the credential references of a unit's effective contents: absolute paths from `LoadCredential=` and `LoadCredentialEncrypted=` in `[Service]`, and names from `Secret=` in `[Container]` (the part before the first comma); paths with systemd specifiers are returned as unchecked (design D2). Verify with unit tests for each directive, a non-absolute name (ignored), a `%i` path (unchecked), whitespace around `=`, and a commented-out line.

## 2. Observation and classification

- [ ] 2.1 In `src/io/observed.rs`, record existence for each reference with `stat` and `podman secret exists`, and the failure reason when a check cannot run (design D1, D4). Verify with stub-based tests for exists, missing, permission denied and `podman` not found.
- [ ] 2.2 Classify units with a missing credential as `blocked` with the causes of reconciliation "Credential pre-flight", and add the `credential not checked` note. Verify with `tests/integration/test_plan.rs` cases for every scenario of that requirement and the new "Missing credential" scenario of "Deterministic action classification", in human and JSON output.

## 3. Apply

- [ ] 3.1 Refuse to apply before the first mutation when a credential-blocked entry exists, with the error of reconciliation "Missing credentials stop apply" (design D3). Verify with a `reconcile_apply` test for its scenario: no file is written and the convergence status is blocked with no retry.
- [ ] 3.2 Document checked credential references, the unchecked cases and the blocking behavior in `skill/core-ops-source-repo/SKILL.md`. Verify that the skill-install tests still pass.

## 4. VM scenario

- [ ] 4.1 Add a fixture repo under `tests/fixtures/verification/repos/credential-preflight/` with a `.container` that reads `LoadCredentialEncrypted=env:/etc/credstore.encrypted/demo.env`, and `tests/fixtures/verification/scenarios/accepted-credential-preflight.yaml` (`source: accepted`, class `regression_detection`). Steps: apply without the credential, create it with `systemd-creds encrypt`, apply again. Assert that the first apply fails with `blocked: missing credential` and leaves the Quadlet directory unchanged, and that the second converges with the container active. Verify with a passing `core-ops-verify run --scenario <file>` on the verification host.

## 5. Gates

- [ ] 5.1 Run `cargo test` and verify it passes.
- [ ] 5.2 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [ ] 5.3 Run `nix develop -c openspec validate credential-preflight --strict` and verify the change is valid.

## Workflow follow-up

- Run `openspec archive credential-preflight` in the PR, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`.
- Update the "Secrets UX" entry in `docs/follow-ups.md` to mark level 1 as done for absolute credential paths and podman secrets.
