# Tasks

## 1. Scan and observation

- [x] 1.1 In `src/io/quadlet.rs`, skip native unit kinds in `read_quadlet_dir_inner` with the warning `native unit in quadlet directory: <file>` (design D1). Verify with scan tests: a `.socket`, `.timer` and `.mount` in the Quadlet directory are not returned and each logs the warning, while `.container`, `.volume`, `.network` and `.pod` still are.
- [x] 1.2 Detect duplicate runtime unit names among Quadlet-directory files before indexing and fail planning with `duplicate observed unit: <unit>: <path> and <path>` (design D2). Verify with a `tests/integration/test_plan.rs` case for the "Same container in two subdirectories" scenario, and with a `tests/integration/test_quadlet_artifacts.rs` case for "Native service next to a leftover container".
- [x] 1.3 Verify the "Stray socket next to the real one" scenario with a `tests/integration/test_quadlet_artifacts.rs` case: plan has no action for `http.socket`, and the stray file is untouched after apply with a `systemctl` stub.

## 2. VM scenario

- [x] 2.1 Add the accepted `regression_detection` scenario `accepted-quadlet-native-stray.yaml` over `quadlet-native-stray-history` (listen-v1, listen-v2): with a stray `web.socket` in the Quadlet directory, applying listen-v2 updates the real socket's listener and leaves the stray file byte-identical. Verify with `core-ops-verify run` on a VM.

## 3. Gates

- [x] 3.1 Run `cargo test` and verify it passes.
- [x] 3.2 Run `cargo clippy --all-targets -- -D warnings` and verify it reports no warnings.
- [x] 3.3 Run `nix develop -c openspec validate quadlet-dir-quadlet-kinds-only --strict` and verify the change is valid.

## Workflow follow-up

- Run `openspec archive quadlet-dir-quadlet-kinds-only` in the PR, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `validate`.
- If `quadlet-managed-root` is archived first, rebase this delta onto its version of "Quadlet directory ownership".
