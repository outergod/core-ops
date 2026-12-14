# Tasks

## 1. README

- [x] 1.1 Rewrite `README.md` in the order of design D1 and D2, with current release governance. Verify with `cargo test --test mod test_distribution`.
- [x] 1.2 Update the README tests and `tests/fixtures/distribution/entrypoint-snapshot.md` to the "Entrypoint README sections" requirement, and point `credibility_location` at `README.md#trust-and-release-model` in `ci.yml` and the fixture.

## 2. Demo

- [x] 2.1 Add `asciinema` and `asciinema-agg` to the dev shell and `docs/record-demo.sh` (design D3).
- [x] 2.2 Record `docs/assets/core-ops-demo.cast` and `.gif` on a retained Fedora CoreOS verification guest. Verify the GIF renders on the PR's Files tab and that the cast contains no private hostnames or addresses.
