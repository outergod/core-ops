# Tasks

## 1. Template recognition and source layout

- [ ] 1.1 Add `is_template_unit_file` and `template_instance_pattern` to `src/core/unit.rs` and insert the kind suffix before the `@` in `systemd_unit_for_quadlet_file` for templates (design D1), with unit tests covering `site-build@.container` → `site-build@*.service`, `cache@.volume` → `cache-volume@.service`, `lan@.network` → `lan-network@*.service`, unchanged non-template names, `backup@.timer` → `backup@*.timer`, `site-build@main.container` (not a template), config paths and `x@.socket.d/10.conf` (never templates); verify with `cargo test unit::`
- [ ] 1.2 In `src/io/repo.rs`, reject template stems on `.pod`, `.mount` and `.automount` with `template unit not supported: <path>`, and `.volume`/`.network`/`.pod` stems with text after an `@` with `template instance file not supported: <path>`, for service and host-overlay files (design D10); add loader tests in `tests/integration/test_quadlet_artifacts.rs` for an accepted `site-build@.container` with a merged drop-in, accepted `backup@.timer`, `cache@.volume` and `site-build@main.container`, a rejected `grp@.pod` and a rejected `cache@main.volume`; verify with `cargo test --test '*' quadlet_artifacts`
- [ ] 1.3 Add the runtime unit uniqueness check to `validate_workloads` in `src/core/validation.rs` (design D13); add tests for `cache@.volume` with `cache-volume@.container` and `data.volume` with `data-volume.container`, both failing with `runtime unit conflict: …` and exit status 1

## 2. Observation and instance discovery

- [ ] 2.1 Skip template workloads in `read_systemd_units` (`src/io/observed.rs`) so no `systemctl show` runs for a template unit (unit-activation/Templates are never queried); add a test that observes a quadlet dir containing `site-build@.container`, desired and not desired, and succeeds with no unit entry for `site-build@.service`
- [ ] 2.2 Add `ObservedState.template_instances` and `read_template_instances` (design D3, D4): run `systemctl list-units` per observed template except volume templates, keep `active`/`activating`/`reloading` units, re-filter by exact prefix/suffix, and on non-zero exit warn and store nothing; put the output parsing in a pure function with unit tests for oneshot `activating`, an excluded `inactive` instance, an escaped `\x2d` name and a failure that only warns

## 3. Planning

- [ ] 3.1 Make templates `manage_unit = false` in `actions_for_diff` and add the final activation-guard pass in `plan()` that drops start/restart/stop actions resolving to a template unit (design D2); add `tests/unit/test_planner.rs` cases: new template → write+reload only; changed template → rewrite+reload only; `app@.socket` with `app@.container` → no `app@.service` action; config consumed by a template → no restart of the template unit
- [ ] 3.2 Add `template_instance_dispositions` and the `restart_template_instances` planner input; emit `StopUnit <instance>` before `RemoveQuadlet` for removed templates and `RestartUnit <instance>` after the reload for changed templates when the flag is set, each with the `template instance of <file>` precondition (design D6); include desired templates that reference an added, changed or removed config file; add planner tests for removal with and without running instances, change with and without the flag, unchanged template with the flag, a config change with and without the flag, template and config changing together (one restart per instance), a volume template with an active instance (no instance actions), and a re-plan after the change producing no instance actions (idempotence)
- [ ] 3.3 Exclude templates from `augment_plan_with_recovery_actions` (`src/core/reconcile.rs`) and from both dependency-driven restart rules in the deterministic planner (design D5); add tests in `tests/integration/test_deterministic_planning.rs` showing a template depending on an updated config stays `no_op` while carrying its instance dispositions, and a new template gets no recovery start
- [ ] 3.4 Exclude templates from `verify_state` (`src/core/verify.rs`); add a test showing a desired template with no instance produces no verification result and convergence is `success`

## 4. Plan model and operator output

- [ ] 4.1 Add `template_instances` to `DeterministicPlannedAction` and `annotate_template_instances`, called from `src/cli/plan.rs` and `src/cli/apply.rs` with the same dispositions the executable plan used (design D7); serialize as `instances` (omitted when empty) and render the human instance lines in `src/cli/report.rs`; add report tests in `tests/integration/test_plan.rs` for `keeps_old_definition`, `restart` and `stop`, for a `no_op` template entry after a config change, for the absent field without instances, and for unchanged summary counts
- [ ] 4.2 Attribute instance actions to the template's target in `src/io/apply.rs` events and remaining-step counts, append `(instance <unit>)` to instance failure messages, and log one info line per kept instance in the apply and agent paths (design D8); add tests in `tests/integration/test_apply_report.rs` for a live `updated` line completing after the restart, one counted update, and a failure block naming the template with the instance in its message, including a config-driven restart on an unchanged template

## 5. CLI and agent plumbing

- [ ] 5.1 Add `--restart-instances` to `PlanArgs` and `ApplyArgs` (`src/cli/args.rs`) and `restart_template_instances` to `ReconcileDependencies`, set at every construction site in `src/main.rs` and `src/cli/` (explain always `false`, rollback honors the flag) (design D9); extend the args tests so the flag parses for `plan` and `apply`, defaults to off and is rejected for `explain`
- [ ] 5.2 Add `--restart-instances` to `AgentArgs` and resolve `CORE_OPS_RESTART_INSTANCES` in `src/main.rs` (`1|true` on, unset/empty/`0|false` off, anything else fails with `invalid CORE_OPS_RESTART_INSTANCES value: <value>` before state is read) and pass it through `AgentConfig` (host-agent/Agent template instance restart opt-in); add tests in `tests/integration/test_agent_service.rs` for the default, the env opt-in, flag precedence and the invalid value
- [ ] 5.3 Document templates (including manual wiring of volume and network templates via `Requires=<p>-volume@%i.service`), instance handling and `--restart-instances` in the README and in the plan/apply `after_help` text, and update the bundled `core-ops skill` guidance on `@` file names; verify `core-ops plan --help` and `core-ops apply --help` show the flag

## 6. VM scenario

- [ ] 6.1 Add the repository-history fixture `tests/fixtures/verification/repos/template-quadlet-history` in the layered format, with revisions `template-v1` (`site-build@.container` as a `Type=oneshot` template whose instance sleeps 600 s, declaring `EnvironmentFile=/etc/site-build/env` and wired by hand to a `cache@.volume` template through `Requires=`/`After=cache-volume@%i.service` and `Volume=systemd-cache-%i:/cache`, plus an ordinary `site-fetch.container` after it in plan order), `template-v2` and `template-v3` (two successive changes to the template contents), `template-v4` (only `/etc/site-build/env` changes) and `template-v5` (both templates removed, `site-fetch.container` kept)
- [ ] 6.2 Add `tests/fixtures/verification/scenarios/accepted-template-quadlet-lifecycle.yaml`: (a) init and apply `template-v1`, which converges with `site-fetch.service` active and no `site-build@.service` or `cache-volume@.service` start in the output; (b) `systemctl start --no-block site-build@main.service`, confirm it is `activating` and that `cache-volume@main.service` is active and the volume `systemd-cache-main` exists; (c) re-run `plan` and `apply`, which both exit 0 and converge, and the instance keeps its `ActiveEnterTimestamp`/`InvocationID`; (d) init `template-v2`: `plan` prints `instance site-build@main.service keeps the old definition until its next start`, and `apply` leaves the instance's `InvocationID` unchanged; (e) init `template-v3`: `plan --restart-instances` prints `will be restarted`, and `apply --restart-instances` changes the instance's `InvocationID` and converges; (f) init `template-v4`: `plan` prints `keeps the old definition` beneath the unchanged template, and `apply --restart-instances` changes the instance's `InvocationID` once and converges; (g) init `template-v5`: `plan` prints `will be stopped` for `site-build@main.service` and lists no instance of `cache@.volume`, `apply` stops `site-build@main.service`, leaves `cache-volume@main.service` alone and removes both template files, and a final `plan` exits 0 with no changes
- [ ] 6.3 Run the scenario with `core-ops-verify run` against the blessed VM profile and record a passing run; add the scenario to the accepted corpus

## 7. Gates

- [ ] 7.1 `cargo build --locked --bin core-ops --bin core-ops-verify --bin core-ops-release` succeeds
- [ ] 7.2 `cargo test` passes
- [ ] 7.3 `cargo clippy --all-targets -- -D warnings` passes
- [ ] 7.4 `nix develop -c openspec validate support-template-quadlets --strict` passes
- [ ] 7.5 `cargo run --bin core-ops-release -- validate --base-ref origin/master` passes on the PR branch. The release intent (`minor`) comes from this change's `## Release` section once the change is archived.

## Workflow follow-up

- Archive in the PR with `openspec archive support-template-quadlets`.
- Then run `cargo run --bin core-ops-release -- prepare --base-ref origin/master` followed by `cargo run --bin core-ops-release -- validate --base-ref origin/master`.
