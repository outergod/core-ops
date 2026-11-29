# Design

## Context

The proposal gives the motivation. This baseline records what core-ops does today. Where the frozen Spec Kit history disagrees with the code, it follows this order: tests > code > later Spec Kit feature > earlier feature > docs/examples.

Sources read:

- Spec Kit: `specs/003-layered-overrides/` (spec.md, data-model.md, contracts/repo-layout.md); `specs/016-source-repository-layout/` (spec.md, data-model.md, contracts/layout.md, contracts/host-yaml.schema.yaml, contracts/service-yaml.schema.yaml, skill/SKILL.md); `specs/017-real-world-validation/` (spec.md, including the synthesis table and edge cases).
- Code: `src/io/repo.rs` (loader, identifier and layout validation, host identity), `src/core/evaluate.rs` (drop-in and config evaluation), `src/core/validation.rs` (service selection, drop-in targets, socket precedence, config paths, duplicate unit names), `src/core/errors.rs`, `src/io/quadlet.rs::parse_quadlet_name`, `src/cli/args.rs`, `src/main.rs` (host override), `scripts/migrate-legacy-source-repo.sh`.
- Tests: `tests/integration/test_source_repo_layout.rs`, `test_host_overrides.rs`, `test_service_selection.rs`, `test_repo_load.rs`, `test_migrate_legacy.rs`, `test_examples_0{1..5}_*.rs`, `test_stateless_authoring.rs`; `tests/unit/test_dropin_order.rs`, `test_socket_dropin_precedence.rs`, `test_evaluation_determinism.rs`, `test_repo_selection.rs`, `test_validation.rs`.
- Probes: the built `core-ops plan/apply/explain --source-repo` binary, run against scratch repositories in a temporary directory, to confirm the exact error text, the exit status and which entries the loader ignores or rejects.

## Goals / Non-Goals

**Goals:** a verified, testable description of the repository shape and of how it is evaluated, with exact error classes.

**Non-Goals:** where evaluated artifacts land on the host and their lifecycle (`quadlet-artifacts`); closed-world config root cleanup and deletion reporting (`reconciliation`); stateless `--source-repo` mode and provenance (`controller-state`); the root README (`distribution`); the skill bundle (`skill-install`).

## Decisions

### D1. Non-socket drop-ins are merged into the unit; socket drop-ins stay separate
- **Spec says:** for every non-`.socket` unit, drop-ins are appended to the unit contents, base first and then host, each sorted by file name. Each `.socket` drop-in becomes its own `<socket>.d/<file>` artifact.
- **Alternative (016 FR-003/FR-004, contracts/layout.md, SKILL.md §5):** the dispatch table deploys every drop-in as a file under `/etc/containers/systemd/<unit>.<ext>.d/` or `/etc/systemd/system/<unit>.<ext>.d/`.
- **Why:** `tests/unit/test_dropin_order.rs` asserts the merged contents `BASE\nA\nB\nHOST`. `tests/integration/test_host_overrides.rs` asserts merged container contents and separate socket drop-in workloads. Host placement paths belong to `quadlet-artifacts`.

### D2. `.automount` is accepted under `systemd/`
- **Spec says:** `systemd/` accepts `.socket`, `.mount`, `.automount`, `.timer`, `.target` and `.path`.
- **Alternative (016 FR-004, contracts/layout.md):** a list of five extensions without `.automount`.
- **Why:** the code accepts Automount for the systemd payload kind, and the migration script lists `automount` too.

### D3. Dot-prefixed entries are ignored; underscore-prefixed entries are rejected
- **Spec says:** `.`-prefixed entries under `services/`, inside service directories and inside the selected host directory are silently ignored. `_`-prefixed directories there fail with `reserved name`. The selected host identifier and `config-root` reject both prefixes. At the repository root, both prefixes are tolerated.
- **Alternative (016 FR-009, SKILL.md §2):** reject service identifiers, host identifiers and payload-kind names that start with either `_` or `.`.
- **Why:** observed behavior. `services/.hidden/` loads without error, and `tests/integration/test_repo_load.rs::tolerates_dotfiles_in_service_directory` locks in dotfile tolerance.

### D4. `_*` subdirectories are not an escape hatch inside a service
- **Spec says:** `services/<svc>/_anything/` fails with `reserved name`, and a `_`-prefixed file at the service root fails as a legacy layout artifact.
- **Alternative (017 edge cases and synthesis table):** a reserved-prefix subdirectory is "the documented escape" for non-payload files.
- **Why:** the code rejects both. The spec does not describe an escape hatch the code lacks.

### D5. Diagnostics are plain messages without source spans
- **Spec says:** each error is identified by its message text: `legacy layout artifact: <path> (run scripts/migrate-legacy-source-repo.sh)`, `invalid service manifest: <path>: <serde detail>`, `validation failed: host '<h>' selects undefined service '<s>' ...` and so on. The CLI prints them as `plan error: <message>`; see D17 for the exit status.
- **Alternative (016 FR-016/FR-017, data-model.md `LayoutError`):** miette diagnostics with source spans that point into `host.yaml` or `service.yaml`.
- **Why:** the `LayoutError` enum in `src/core/errors.rs` is never constructed. The loader returns `RepoError` display strings. The serde detail does name the key and the line and column, which covers the substance of FR-017.

### D6. Orphan drop-in detection names the target unit and checks all selected services
- **Spec says:** a drop-in whose target unit name does not exist among the units of selected services fails with `validation failed: drop-in target does not exist: <unit>`.
- **Alternative (016 FR-013, failure modes):** `orphan drop-in at <path>`, naming the drop-in path.
- **Why:** the `OrphanDropIn` variant is never constructed, and `test_source_repo_layout.rs::orphan_dropin_rejected` accepts the target name in the message. Validation checks the union of selected services, but a base drop-in is applied only to units of its own service. A base drop-in in service A that targets a unit in service B therefore passes validation and is silently not applied. The spec does not describe that outcome; it is raised as a reviewer concern.

### D7. Destination conflicts are detected in two places
- **Spec says:** duplicate base config destinations, and duplicate overlay config destinations, fail at load with `destination conflict at ...`. Duplicate unit file names fail at planning with `validation error: duplicate unit name: <unit>` (exit 1). A host overlay config file at a base file's destination is a replacement.
- **Alternative (016 FR-011):** any two source files that compute to one destination fail with a single load error.
- **Why:** code and tests (`destination_conflict_across_services_rejected`, `tests/unit/test_validation.rs::fails_on_duplicate_unit_name`).

### D8. Host config overlays may add files, but only inside a populated root
- **Spec says:** an overlay config file replaces the base file at the same destination or adds a new one. Its `/etc/<root>/` must already hold base config of a selected service; otherwise `host config override outside selected services`.
- **Alternative (016 FR-005, SKILL.md §6.b):** "whole-file replacements" only. 003 FR-013 says "directory layering" but defines no constraint.
- **Why:** observed behavior. Additions are accepted, and an overlay for a service without base config is rejected. Neither rule appears in Spec Kit.

### D9. Only the selected host is read; every service is validated
- **Spec says:** directories of other hosts are not read. Every service under `services/` is loaded and validated, selected or not.
- **Alternative:** Spec Kit says nothing about either. One could expect whole-repository validation, or validation of selected services only.
- **Why:** `load_host_overrides` reads only `hosts/<resolved>/`, and `load_service_catalog` walks all of `services/`. Both were confirmed by probe.

### D10. Determinism is stated as output equality only
- **Spec says:** identical desired state across loads of an unchanged tree. No internal ordering is specified.
- **Alternatives:** "services are processed in lex order of `<svc-id>`" (contracts/layout.md, SKILL.md §9); or "units ordered by file name and config files by destination" (an earlier draft of this baseline).
- **Why:** services are iterated in `host.yaml` order. Base units are sorted by name, but generated mount units, socket drop-ins and config files are appended after them, so the desired-state list is not globally sorted, and its order is not an operator-visible contract (plan ordering belongs to `reconciliation`/`operator-output`). Equality across loads is what is tested (`repeated_load_yields_identical_workloads`, `evaluation_is_deterministic_for_same_input`).

### D11. A literal `config/etc/` subdirectory is accepted
- **Spec says:** `config/etc/foo` deploys to `/etc/<root>/etc/foo`.
- **Alternative (SKILL.md §10):** lists `services/<svc>/config/etc/<config-root>/<rel>` as no longer accepted.
- **Why:** `test_source_repo_layout.rs::literal_etc_subdir_under_config_is_legitimate`. The migration script flattens the legacy mirror; the loader does not detect it.

### D12. The 003 repository model and config-root inference are superseded by 016
- **Spec says:** the 016 model (`quadlet/`, `systemd/`, `config/`, and `hosts/<h>/<svc>/` overlays), with `config-root` defaulting to the service identifier.
- **Alternative (003):** `quadlet-overrides/` and `hosts/<h>/overrides/`, with config destinations mirrored as `config/etc/<root>/...` and roots taken from target paths rather than the service name.
- **Why:** 016 is later, and the 003 paths are now rejected as legacy artifacts.

### D13. Host identity precedence
- **Spec says:** `--host`, then a non-empty `CORE_OPS_HOST`, then the OS hostname.
- **Alternative (003 FR-004):** "hostname by default, with an explicit CLI/env override", with no precedence between CLI and environment.
- **Why:** `main.rs` writes `--host` into `CORE_OPS_HOST` before loading, so the flag wins. The hostname fallback has no test, so it rests on code evidence only.

### D14. Constraints that Spec Kit never mentioned
- **Spec says:** every payload file (unit, drop-in, config) must be UTF-8 (`repo io error` otherwise); load failures carry a `plan error:` prefix; a host overlay must be named after a selected service; files directly under `services/` are rejected; an empty `services` list is accepted; a YAML number as `config-root` is taken as text; a blank `--host` falls back to the OS hostname.
- **Alternative:** leave these out of the spec as incidental.
- **Why:** each is externally observable, and operators can hit it. Writing them down now avoids surprises later.

### D15. `host.yaml` list uniqueness is not specified
- **Spec says:** nothing about duplicate entries in `services`.
- **Alternative (016 host-yaml.schema.yaml):** `uniqueItems: true`.
- **Why:** the loader does not check for duplicates. A duplicated entry fails only indirectly, as a destination conflict or a duplicate unit name, depending on content. Specifying a uniqueness rule would describe something the code does not do.

### D16. Examples and migration script belong to this capability; README text, hygiene and stateless mode do not
- **Spec says:** five examples that load and plan for host `example`; the migration script's interface, idempotence, refusal to overwrite and preservation of destinations.
- **Alternative:** specify each example README's sections (017 FR-004) and the domain and IP hygiene rules (017 FR-008/FR-009), or leave out the migration script as a one-off.
- **Why:** README contents and hygiene have no automated check, so the ledger records them as process. The migration script is in-tree and tested, and every legacy-artifact error points to it. Stateless `--source-repo` semantics (017 FR-010 to FR-016) go to `controller-state`.

### D17. Load-failure exit status differs between modes
- **Spec says:** load failures print `plan error: <message>` in both modes, exit 65 with `--source-repo` and exit 1 in init'd mode, where paths name the temporary clone.
- **Alternative (an earlier draft of this baseline, 017 contracts/cli-flag.md):** exit 65 everywhere.
- **Why:** only the stateless path maps loader errors to 65; the init'd path uses the generic plan error class (exit 1). Confirmed by probe with `core-ops init` against a committed legacy tree. Unifying the codes is a behavior change for a follow-up.

### D18. `..` is rejected as a substring, not only as a path segment
- **Spec says:** any config destination containing `..` anywhere fails with `config path traversal not allowed`, so a file `config/a..b` or a `config-root: a..b` is rejected.
- **Alternative (016 FR-010):** reject only destinations that escape `/etc/<config-root>/` through `..` segments.
- **Why:** the plan-time check is a substring test; probe confirmed `config/a..b` fails. The over-rejection is recorded as a reviewer concern rather than hidden.

### D19. Cross-service drop-in targeting is not specified
- **Spec says:** base drop-ins merge into units of their own service; host overlay drop-ins are applied after them. Nothing is said about drop-ins that target another service's unit.
- **Alternative:** specify the observed behavior: a base drop-in in service A targeting service B's unit passes validation and is silently dropped (D6), and a drop-in under `hosts/<h>/A/` targeting B's unit is applied to B.
- **Why:** both look unintended (the overlay-directory check exists precisely to prevent cross-service drift). Writing them into the baseline would lock in defects; they are raised as reviewer concerns for a follow-up change.

### D20. "Verbatim" is narrowed to "not templated"
- **Spec says:** requirement `Payload contents are not templated`: no templating, placeholder substitution or format-aware merge; config contents are byte for byte.
- **Alternative (an earlier draft):** `Payload contents are passed through verbatim`.
- **Why:** native units gain a `# managed-by: core-ops` marker and containers/pods can gain mount dependency directives (specified by `quadlet-artifacts` and `mount-management`), so unit contents are not strictly verbatim.

## Risks / Trade-offs

- [Cross-service base drop-ins are validated and then dropped (D6); host overlay drop-ins can target another service's unit (D19)] → Raised as reviewer concerns. A follow-up change can reject or apply them.
- [`..` substring over-rejection (D18) and mode-dependent exit status (D17)] → Specified as observed; a follow-up delta can tighten them.
- [The spec pins exact error text] → The text is what operators and tests see today. Future rewording needs a MODIFIED delta, which is intended.
- [SKILL.md disagrees with this spec on D1, D2, D3, D6, D10 and D11] → Recorded under `skill-install`. The bundle is shipped verbatim, so correcting its text is a separate change.

## Constitution Check

- Principle 10 (Tests Define the Contract): every requirement cites tests or code. This baseline documents existing behavior and changes no host-visible behavior, so it is exempt from the VM-backed scenario requirement.
- Principle 13 (Release Governance and Intent): `Intent: none`; documentation only, no shipped inputs change.
