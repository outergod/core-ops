## 1. Harness

- [x] 1.1 Drain stdout and stderr on reader threads in `run_output_with_timeout` (`src/io/guest.rs`), keeping the timeout kill (design D1); add a unit test where a command prints more than a pipe holds within its timeout and the full output comes back
- [x] 1.2 Write `/etc/zincati/config.d/90-disable-auto-updates.toml` (`[updates] enabled = false`) in `infra/ignition/dhcp.bu.tpl` and `infra/ignition/static-ip.bu.tpl` (design D2)
- [x] 1.3 Remove the `disable-auto-updates` step from `tests/fixtures/verification/scenarios/accepted-template-quadlet-lifecycle.yaml`

## 2. Verification

- [x] 2.1 Rerun `accepted-template-quadlet-lifecycle` with `core-ops-verify run` on the blessed VM and record a passing run. Exemption from a new accepted scenario: no core-ops host behavior changes (design Constitution Check)

## 3. Gates

- [x] 3.1 `cargo test` passes
- [x] 3.2 `cargo clippy --all-targets -- -D warnings` passes
- [x] 3.3 `nix develop -c openspec validate fix-verify-guest-hangs --strict` passes
- [x] 3.4 In the PR: `openspec archive fix-verify-guest-hangs`, then `cargo run --bin core-ops-release -- prepare --base-ref origin/master` and `validate --base-ref origin/master`
