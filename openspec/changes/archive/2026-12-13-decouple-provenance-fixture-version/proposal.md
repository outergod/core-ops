# Proposal

## Why

`controller_version_provenance_matches_cargo_package_version` asserted that the static fixture `tests/fixtures/provenance_state/valid-success.json` records the current `Cargo.toml` version. It exercises no controller code, yet every release had to bump the fixture by hand. `core-ops-release prepare` does not touch it, so release PRs repeatedly failed CI after `prepare`. The controller's own version reporting is already covered by tests that read `CARGO_PKG_VERSION` directly (`build_info::tests::current_release_identity_uses_package_version`, `core_ops_version_surface_exposes_release_identity`).

## What Changes

- Remove the test. The fixture keeps a `controller.version` value, which no longer has to track the package version.

## Impact

- `tests/integration/test_status_contract.rs` only. No shipped input, no behavior change.

## Release

- Intent: none
