use clap::Parser;
use core_ops::build_info::{BUILD_REVISION, BUILD_TIME, BUILD_TREE_STATE};
use core_ops::cli::agent as agent_cmd;
use core_ops::cli::args::{Cli, Commands, SkillOp};
use core_ops::cli::common as cli_common;
use core_ops::cli::init as init_cmd;
use core_ops::cli::{apply as apply_cmd, explain as explain_cmd, plan as plan_cmd};
use core_ops::core::errors::{CoreError, StateError};
use core_ops::core::reconcile::ReconcileDependencies;
use core_ops::core::types::{FailureClass, RunStatus};
use core_ops::io::state::{
    read_persisted_state, resolve_state_file, CONTROLLER_BUILD_TIME_ENV, CONTROLLER_REVISION_ENV,
    CONTROLLER_TREE_STATE_ENV, CONTROLLER_VERSION_ENV,
};
use core_ops::io::source_ref::{detect_provenance, SourceRefError};
use core_ops::io::systemd::SYSTEMD_UNIT_DIR_ENV;
use core_ops::io::{audit as audit_io, observed, repo};
use log::LevelFilter;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread;
use std::time::Duration;

fn main() {
    set_controller_provenance_defaults();
    init_logging();
    let cli = Cli::parse();
    if let Err(err) = run(cli) {
        let exit_code = err.exit_code.unwrap_or(1);
        let report = cli_common::report_error(err);
        eprintln!("{:?}", report);
        std::process::exit(exit_code);
    }
}

fn run(cli: Cli) -> Result<(), CoreError> {
    match cli.command {
        Commands::Init(args) => {
            init_cmd::run_init(&args)?;
            println!("initialized");
            Ok(())
        }
        Commands::Plan(args) => {
            let quadlet_dir = args.quadlet_dir;
            let audit_dir = args.audit_dir;
            let json = args.json;
            let verbose = args.verbose;
            let restart_template_instances = args.restart_instances;
            let adopt = args.adopt;
            set_systemd_unit_dir(&args.systemd_unit_dir);
            set_host_override(&args.host);

            // Stateless mode (--source-repo): bypass init'd state lookup
            // entirely. Per FR-012 + the dedicated `plan_stateless`
            // engine, writes nothing to /var/lib/core-ops/ AND reads
            // no persisted controller state — corrupt/unreadable
            // /var/lib/core-ops/* cannot derail a stateless run.
            // Honors --audit-dir when explicitly set (clarification Q4).
            if let Some(source_repo) = args.source_repo {
                let source = detect_provenance(&source_repo).map_err(map_source_ref_error)?;
                let repo_path = source.repo_path.clone();
                let requested_repository = source.requested_repository.clone();
                let requested_ref = source.requested_ref.clone();
                let ownership = observed::QuadletOwnership {
                    baseline: None,
                    adopt,
                };
                let deps = ReconcileDependencies {
                    load_desired: &|| {
                        repo::load_desired_state_from_path(
                            &repo_path,
                            &requested_repository,
                            &requested_ref,
                        )
                        .map_err(map_stateless_layout_error)
                    },
                    read_observed: &|desired| {
                        observed::read_observed_state_with_ownership(
                            &quadlet_dir,
                            Some(desired),
                            None,
                            &ownership,
                        )
                        .map_err(map_plan_error)
                    },
                    apply_plan: &|_, _| Ok(()),
                    restart_template_instances,
                };
                let output = plan_cmd::plan_stateless(&deps, verbose)?;
                audit_io::emit_journal_event(&output.audit_event).map_err(map_plan_error)?;
                if let Some(dir) = audit_dir {
                    let audit_path = audit_io::write_audit_record(&dir, &output.audit_record)
                        .map_err(map_plan_error)?;
                    if !json {
                        println!("audit {}", audit_path);
                    }
                }
                if json {
                    println!("{}", output.machine);
                } else {
                    println!("{}", output.summary);
                }
                return Ok(());
            }

            let (repo_source, rev) = resolve_repo_from_state(None)?;
            let ownership = plan_cmd::initd_quadlet_ownership(adopt)?;

            let deps = ReconcileDependencies {
                load_desired: &|| {
                    repo::load_desired_state(&repo_source, &rev).map_err(map_plan_error)
                },
                read_observed: &|desired| {
                    observed::read_observed_state_with_ownership(
                        &quadlet_dir,
                        Some(desired),
                        None,
                        &ownership,
                    )
                    .map_err(map_plan_error)
                },
                apply_plan: &|_, _| Ok(()),
                restart_template_instances,
            };

            let output = plan_cmd::plan(&deps, verbose)?;
            audit_io::emit_journal_event(&output.audit_event).map_err(map_plan_error)?;
            if let Some(dir) = audit_dir {
                let audit_path = audit_io::write_audit_record(&dir, &output.audit_record)
                    .map_err(map_plan_error)?;
                if !json {
                    println!("audit {}", audit_path);
                }
            }

            if json {
                println!("{}", output.machine);
            } else {
                println!("{}", output.summary);
            }
            Ok(())
        }
        Commands::Apply(args) => {
            let rollback_to = args.rollback_to;
            let rollback_plan_only = args.rollback_plan_only;
            let quadlet_dir = args.quadlet_dir;
            let audit_dir = args.audit_dir;
            let json = args.json;
            let verbose = args.verbose;
            let no_reload = args.no_reload;
            let restart_template_instances = args.restart_instances;
            let adopt = args.adopt;
            set_systemd_unit_dir(&args.systemd_unit_dir);
            set_host_override(&args.host);

            // Stateless mode (--source-repo): bypass init'd state, never
            // mutate /var/lib/core-ops/status.json (FR-013, SC-009).
            // Audit records are written; the persisted controller state
            // is left byte-identical pre/post.
            //
            // Stateless and init'd share the apply dispatch ladder
            // below: the same `ApplyTarget` abstraction feeds the same
            // three streaming variants (`apply_with_report{,_streaming,_streaming_interactive}`).
            // The single divergence is that rollback (`--rollback-to`)
            // is init'd-only — it requires the persisted retention
            // chain `core-ops init` sets up.
            if args.source_repo.is_some() && rollback_to.is_some() {
                return Err(CoreError::new(
                    FailureClass::Apply,
                    "--rollback-to is incompatible with stateless --source-repo \
                         (rollback requires the persisted retention chain set by 'core-ops init')"
                        .to_string(),
                ));
            }

            let stateless_source = if let Some(source_repo) = args.source_repo.as_ref() {
                Some(detect_provenance(source_repo).map_err(map_source_ref_error)?)
            } else {
                None
            };

            let state_file = if stateless_source.is_some() || args.force_no_state {
                // Stateless mode: never read or write `/var/lib/core-ops/status.json`.
                None
            } else {
                Some(resolve_state_file(args.state_file))
            };

            let mut streamed_human_output = false;
            let output = if let Some(target_revision_id) = rollback_to.as_deref() {
                // Rollback is permitted from Detached state — only require repo (not ref) from state.
                let (repo_source, _) = resolve_repo_from_state(state_file.clone())?;
                apply_cmd::execute_rollback_with_report(
                    &repo_source,
                    target_revision_id,
                    &quadlet_dir,
                    !no_reload,
                    restart_template_instances,
                    state_file.clone(),
                    rollback_plan_only,
                )?
            } else {
                let target = if let Some(source) = stateless_source.as_ref() {
                    apply_cmd::ApplyTarget::stateless(source.clone())
                } else {
                    let (repo_source, rev) = resolve_from_state(state_file.clone())?;
                    apply_cmd::ApplyTarget::initd(repo_source, rev, state_file.clone())
                }
                .with_adopt(adopt);

                if json {
                    apply_cmd::apply_with_report(
                        &target,
                        &quadlet_dir,
                        !no_reload,
                        restart_template_instances,
                    )?
                } else {
                    let stdout = io::stdout();
                    let interactive = stdout.is_terminal();
                    streamed_human_output = true;
                    let mode = if verbose {
                        core_ops::cli::report::ApplyHumanMode::Verbose
                    } else {
                        core_ops::cli::report::ApplyHumanMode::Default
                    };
                    if interactive {
                        let mut handle = io::stdout();
                        let mut spinner = InteractiveApplyDisplay::new();
                        let output = apply_cmd::apply_with_report_streaming_interactive(
                            &target,
                            &quadlet_dir,
                            !no_reload,
                            restart_template_instances,
                            mode,
                            |event| {
                                let _ = spinner.render(&mut handle, event);
                            },
                        )?;
                        let _ = spinner.finish(&mut handle);
                        output
                    } else {
                        let mut handle = stdout.lock();
                        apply_cmd::apply_with_report_streaming(
                            &target,
                            &quadlet_dir,
                            !no_reload,
                            restart_template_instances,
                            mode,
                            |chunk| {
                                let _ = handle.write_all(chunk.as_bytes());
                                let _ = handle.flush();
                            },
                        )?
                    }
                }
            };
            let run = output.result.run.clone();
            // Stateless mode (no state_file) builds a synthetic
            // PersistedProvenanceState carrying path-based provenance +
            // the actual run outcome so the audit event surfaces the
            // same fields as init'd mode (vs. the old prevailing
            // `reconciliation_status = "never_run"` bug).
            let stateless_provenance = stateless_source.as_ref().map(|_| {
                apply_cmd::synthetic_stateless_provenance(
                    output
                        .result
                        .desired
                        .requested_repository
                        .as_deref()
                        .unwrap_or(""),
                    output
                        .result
                        .desired
                        .requested_ref
                        .as_deref()
                        .unwrap_or(""),
                    &output.result.desired.revision_id,
                    run.status.clone(),
                )
            });
            let initd_persisted = state_file
                .as_ref()
                .and_then(|path| read_persisted_state(path).ok().flatten());
            let event = core_ops::core::audit::build_audit_event(
                &run,
                Some(&output.plan),
                &output.result.verification_results,
                stateless_provenance.as_ref().or(initd_persisted.as_ref()),
            );
            audit_io::emit_journal_event(&event).map_err(map_apply_error)?;
            if let Some(dir) = audit_dir {
                let mut record = core_ops::core::audit::build_audit_record(
                    &run.run_id,
                    Vec::new(),
                    &output.plan,
                    output.result.verification_results.clone(),
                );
                record
                    .operator_messages
                    .push(core_ops::core::audit::summarize_evaluation(
                        &output.result.desired,
                    ));
                let _ = audit_io::write_audit_record(&dir, &record).map_err(map_apply_error)?;
            }

            if json {
                println!("{}", output.machine_report);
            } else if !streamed_human_output {
                if verbose {
                    println!("{}", output.verbose_report);
                } else {
                    println!("{}", output.human_report);
                }
            }
            if run.status == RunStatus::Failure {
                std::process::exit(1);
            }
            Ok(())
        }
        Commands::Agent(args) => {
            let restart_template_instances = agent_cmd::resolve_restart_instances(
                args.restart_instances,
                std::env::var_os(agent_cmd::RESTART_INSTANCES_ENV)
                    .map(|value| value.to_string_lossy().into_owned())
                    .as_deref(),
            )?;
            let quadlet_dir = agent_cmd::resolve_quadlet_dir(
                args.quadlet_dir,
                std::env::var_os("CORE_OPS_QUADLET_DIR"),
            );
            if let Some(systemd_unit_dir) = args
                .systemd_unit_dir
                .or_else(|| std::env::var_os(SYSTEMD_UNIT_DIR_ENV).map(PathBuf::from))
            {
                std::env::set_var(SYSTEMD_UNIT_DIR_ENV, systemd_unit_dir);
            }
            if let Some(host_override) = args.host.or_else(|| std::env::var("CORE_OPS_HOST").ok()) {
                std::env::set_var("CORE_OPS_HOST", host_override);
            }
            let audit_dir = args
                .audit_dir
                .or_else(|| std::env::var_os("CORE_OPS_AUDIT_DIR").map(PathBuf::from));
            let state_file = Some(resolve_state_file(args.state_file));
            let lock_path = args
                .lock_path
                .or_else(|| std::env::var_os("CORE_OPS_LOCK_PATH").map(PathBuf::from));

            let config = agent_cmd::AgentConfig {
                quadlet_dir,
                audit_dir,
                state_file,
                reload_systemd: !args.no_reload,
                lock_path,
                restart_template_instances,
            };

            match agent_cmd::run_agent(&config)? {
                agent_cmd::AgentExitReason::Uninitialized => {
                    log::info!("core-ops agent: not initialized, exiting cleanly");
                    Ok(())
                }
                agent_cmd::AgentExitReason::Detached { revision } => {
                    println!(
                        "controller is detached at revision {}; apply and agent reconciliation are paused until re-attached via 'core-ops init <repository> <ref> --force'",
                        revision
                    );
                    Ok(())
                }
                agent_cmd::AgentExitReason::Completed(output) => {
                    println!("{}", output.report);
                    if output.run.status == RunStatus::Failure {
                        std::process::exit(1);
                    }
                    Ok(())
                }
            }
        }
        Commands::Status(args) => {
            println!("{}", core_ops::cli::status::render_status(args.state_file));
            Ok(())
        }
        Commands::Explain(args) => {
            set_systemd_unit_dir(&args.systemd_unit_dir);
            set_host_override(&args.host);

            // Stateless mode (--source-repo): pure-read; writes nothing
            // anywhere AND reads no persisted controller state — uses
            // the dedicated `explain_stateless` engine that bypasses
            // last_applied / deterministic-state lookups (FR-011a).
            if let Some(source_repo) = args.source_repo {
                let source = detect_provenance(&source_repo).map_err(map_source_ref_error)?;
                let repo_path = source.repo_path.clone();
                let requested_repository = source.requested_repository.clone();
                let requested_ref = source.requested_ref.clone();
                let deps = ReconcileDependencies {
                    load_desired: &|| {
                        repo::load_desired_state_from_path(
                            &repo_path,
                            &requested_repository,
                            &requested_ref,
                        )
                        .map_err(map_stateless_layout_error)
                    },
                    read_observed: &|desired| {
                        observed::read_observed_state(&args.quadlet_dir, Some(desired), None)
                            .map_err(map_plan_error)
                    },
                    apply_plan: &|_, _| Ok(()),
                    // Explain shows the default instance dispositions.
                    restart_template_instances: false,
                };
                let output = explain_cmd::explain_stateless(&deps, &args.object)?;
                if args.json {
                    println!("{}", output.machine);
                } else {
                    println!("{}", output.human);
                }
                return Ok(());
            }

            let (repo_source, revision) =
                explain_cmd::resolve_explain_target()?;
            // Same ownership as `plan`, so a file the baseline lets apply
            // adopt is not explained as blocked.
            let ownership = plan_cmd::initd_quadlet_ownership(false)?;
            let deps = ReconcileDependencies {
                load_desired: &|| {
                    repo::load_desired_state(&repo_source, &revision).map_err(map_plan_error)
                },
                read_observed: &|desired| {
                    observed::read_observed_state_with_ownership(
                        &args.quadlet_dir,
                        Some(desired),
                        None,
                        &ownership,
                    )
                    .map_err(map_plan_error)
                },
                apply_plan: &|_, _| Ok(()),
                restart_template_instances: false,
            };
            let output = explain_cmd::explain(&deps, &args.object)?;
            if args.json {
                println!("{}", output.machine);
            } else {
                println!("{}", output.human);
            }
            Ok(())
        }
        Commands::Skill(args) => match args.op {
            SkillOp::Install(install_args) => {
                match core_ops::cli::skill::run(&install_args) {
                    Ok(()) => Ok(()),
                    Err(report) => {
                        eprintln!("{report:?}");
                        std::process::exit(1);
                    }
                }
            }
        },
    }
}

struct InteractiveApplyDisplay {
    active: Option<SpinnerHandle>,
}

struct SpinnerHandle {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl SpinnerHandle {
    fn start(line: String) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            const FRAMES: [&str; 4] = ["◰", "◳", "◲", "◱"];
            let mut index = 0usize;
            while !stop_flag.load(Ordering::Relaxed) {
                let frame = FRAMES[index % FRAMES.len()];
                let _ = write!(io::stdout(), "\r\x1b[2K{} {}", line, frame);
                let _ = io::stdout().flush();
                index += 1;
                thread::sleep(Duration::from_millis(100));
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }

    fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl InteractiveApplyDisplay {
    fn new() -> Self {
        Self { active: None }
    }

    fn render(
        &mut self,
        handle: &mut impl Write,
        event: core_ops::cli::report::ApplyInteractiveEvent,
    ) -> io::Result<()> {
        match event {
            core_ops::cli::report::ApplyInteractiveEvent::Begin(text)
            | core_ops::cli::report::ApplyInteractiveEvent::Finish(text) => {
                self.stop_active();
                handle.write_all(text.as_bytes())?;
                handle.flush()
            }
            core_ops::cli::report::ApplyInteractiveEvent::Started { line, .. } => {
                self.stop_active();
                self.active = Some(SpinnerHandle::start(line));
                Ok(())
            }
            core_ops::cli::report::ApplyInteractiveEvent::Terminal { block, .. } => {
                self.stop_active();
                handle.write_all(b"\r\x1b[2K")?;
                handle.write_all(block.as_bytes())?;
                handle.flush()
            }
        }
    }

    fn finish(&mut self, handle: &mut impl Write) -> io::Result<()> {
        self.stop_active();
        handle.flush()
    }

    fn stop_active(&mut self) {
        if let Some(active) = self.active.take() {
            active.stop();
        }
    }
}

fn init_logging() {
    if systemd_journal_logger::connected_to_journal() {
        if let Ok(logger) = systemd_journal_logger::JournalLog::new() {
            let _ = logger.install();
            log::set_max_level(LevelFilter::Info);
        }
    }
}

fn map_plan_error<E: std::fmt::Display>(err: E) -> CoreError {
    CoreError::new(core_ops::core::types::FailureClass::Plan, err.to_string())
}

fn map_apply_error<E: std::fmt::Display>(err: E) -> CoreError {
    CoreError::new(core_ops::core::types::FailureClass::Apply, err.to_string())
}

/// Map `--source-repo` validation errors to `CoreError`, threading
/// the documented process exit code (`contracts/cli-flag.md` Error
/// semantics: 64 = `EX_USAGE` for missing/non-directory paths, 66 =
/// path-shape for canonicalize failures). The exit code is set on
/// `CoreError.exit_code` and consumed by `main()` so automation can
/// distinguish usage errors from unrelated apply failures via exit
/// status alone, without parsing stderr.
fn map_source_ref_error(err: SourceRefError) -> CoreError {
    let exit_code = err.exit_code();
    CoreError::with_exit_code(FailureClass::Plan, err.to_string(), exit_code)
}

/// Map a `RepoError` (parser/layout failure) surfaced from
/// `load_desired_state_from_path` in stateless mode to `CoreError`
/// with exit code 65 (`EX_DATAERR`) per `contracts/cli-flag.md`
/// Error semantics: "<PATH> is a directory but layout is invalid →
/// 65". A directory that exists but is not a spec/016-conformant
/// source-repo (e.g., missing `services/`, legacy artifacts at the
/// root, malformed `service.yaml`) hits this path. Distinct from
/// usage errors (64) and path-shape errors (66) so automation can
/// classify by exit status alone.
fn map_stateless_layout_error<E: std::fmt::Display>(err: E) -> CoreError {
    CoreError::with_exit_code(FailureClass::Plan, err.to_string(), 65)
}


/// Read `(repository, requested_ref)` from state, allowing Detached state.
/// Used only for the rollback path where Detached is a valid entry point.
fn resolve_repo_from_state(
    state_file_override: Option<std::path::PathBuf>,
) -> Result<(String, String), CoreError> {
    let state_path = resolve_state_file(state_file_override);
    let state = match read_persisted_state(&state_path) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return Err(CoreError::new(
                FailureClass::Plan,
                format!(
                    "not initialized; run 'core-ops init <repository> <ref>' first ({})",
                    state_path.display()
                ),
            ));
        }
        Err(StateError::Corrupt(path)) => {
            return Err(CoreError::new(
                FailureClass::Plan,
                format!(
                    "state file at {} is corrupt or unreadable; run 'core-ops init <repository> <ref> --force' to recover",
                    path
                ),
            ));
        }
        Err(err) => {
            return Err(CoreError::new(FailureClass::Plan, err.to_string()));
        }
    };
    // Detached state is intentionally allowed here — rollback from Detached is valid.
    Ok((
        state.desired_state.repository,
        state.desired_state.requested_ref,
    ))
}

fn resolve_from_state(
    state_file_override: Option<std::path::PathBuf>,
) -> Result<(String, String), CoreError> {
    let state_path = resolve_state_file(state_file_override);
    let state = match read_persisted_state(&state_path) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return Err(CoreError::new(
                FailureClass::Plan,
                format!(
                    "not initialized; run 'core-ops init <repository> <ref>' first ({})",
                    state_path.display()
                ),
            ));
        }
        Err(StateError::Corrupt(path)) => {
            return Err(CoreError::new(
                FailureClass::Plan,
                format!(
                    "state file at {} is corrupt or unreadable; run 'core-ops init <repository> <ref> --force' to recover",
                    path
                ),
            ));
        }
        Err(err) => {
            return Err(CoreError::new(FailureClass::Plan, err.to_string()));
        }
    };
    if state.detached {
        return Err(CoreError::new(
            FailureClass::Plan,
            format!(
                "controller is in Detached state; run 'core-ops init --force <repository> <ref>' to reinitialize ({})",
                state_path.display()
            ),
        ));
    }
    Ok((
        state.desired_state.repository,
        state.desired_state.requested_ref,
    ))
}

fn set_systemd_unit_dir(value: &Option<PathBuf>) {
    if let Some(dir) = value {
        std::env::set_var(SYSTEMD_UNIT_DIR_ENV, dir);
    }
}

fn set_host_override(value: &Option<String>) {
    if let Some(host) = value {
        std::env::set_var("CORE_OPS_HOST", host);
    }
}

fn set_controller_provenance_defaults() {
    if std::env::var_os(CONTROLLER_VERSION_ENV).is_none() {
        std::env::set_var(CONTROLLER_VERSION_ENV, canonical_controller_version());
    }
    if std::env::var_os(CONTROLLER_REVISION_ENV).is_none() {
        if let Some(revision) = BUILD_REVISION {
            std::env::set_var(CONTROLLER_REVISION_ENV, revision);
        }
    }
    if std::env::var_os(CONTROLLER_BUILD_TIME_ENV).is_none() {
        if let Some(build_time) = BUILD_TIME {
            std::env::set_var(CONTROLLER_BUILD_TIME_ENV, build_time);
        }
    }
    if std::env::var_os(CONTROLLER_TREE_STATE_ENV).is_none() {
        std::env::set_var(CONTROLLER_TREE_STATE_ENV, BUILD_TREE_STATE);
    }
}

fn canonical_controller_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
