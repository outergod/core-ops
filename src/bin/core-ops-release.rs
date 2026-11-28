use clap::{Args, Parser, Subcommand};
use core_ops::build_info::long_version_text;
use core_ops::cli::common as cli_common;
use core_ops::cli::report::{format_release_governance_json, format_release_governance_report};
use core_ops::core::errors::CoreError;
use core_ops::core::release_governance::{
    evaluate_release_governance, parse_cargo_package_name, prepare_changelog,
    set_cargo_lock_version, set_cargo_toml_version, GovernanceStatus,
};
use core_ops::core::types::FailureClass;
use core_ops::io::release_governance::{load_governance_input, resolve_range, ChangeSetRange};
use std::fs;
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

#[derive(Parser, Debug, Clone)]
#[command(
    name = "core-ops-release",
    version = long_version_text(),
    long_version = long_version_text(),
    about = "Dedicated release-governance entrypoint for CoreOps maintainers and CI"
)]
pub struct ReleaseCli {
    #[command(subcommand)]
    pub command: ReleaseCommands,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ReleaseCommands {
    /// Check that the change set's version, Cargo.lock and CHANGELOG match
    /// the release intent of the OpenSpec changes it archives.
    Validate(ValidateArgs),
    /// Write the derived version into Cargo.toml and Cargo.lock and the
    /// derived section into CHANGELOG.md (working tree against --base-ref).
    Prepare(PrepareArgs),
}

#[derive(Args, Debug, Clone)]
pub struct ValidateArgs {
    #[arg(long, default_value = ".")]
    pub repo_root: PathBuf,
    #[arg(long)]
    pub base_ref: Option<String>,
    #[arg(long)]
    pub head_ref: Option<String>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone)]
pub struct PrepareArgs {
    #[arg(long, default_value = ".")]
    pub repo_root: PathBuf,
    /// The commit the change set will merge onto, e.g. `origin/master`.
    #[arg(long)]
    pub base_ref: String,
}

fn main() {
    let cli = ReleaseCli::parse();
    if let Err(err) = run_and_exit(cli) {
        let report = cli_common::report_error(err);
        eprintln!("{:?}", report);
        std::process::exit(1);
    }
}

fn run_and_exit(cli: ReleaseCli) -> Result<(), CoreError> {
    match cli.command {
        ReleaseCommands::Validate(args) => {
            let range = resolve_range(
                &args.repo_root,
                args.base_ref.as_deref(),
                args.head_ref.as_deref(),
            )?;
            let input = load_governance_input(&args.repo_root, &range)?;
            let result = evaluate_release_governance(&input)?;
            if args.json {
                println!("{}", format_release_governance_json(&result));
            } else {
                println!("{}", format_release_governance_report(&result));
            }
            if result.overall_status == GovernanceStatus::Failed {
                std::process::exit(1);
            }
        }
        ReleaseCommands::Prepare(args) => prepare(&args.repo_root, &args.base_ref)?,
    }
    Ok(())
}

fn prepare(repo_root: &Path, base_ref: &str) -> Result<(), CoreError> {
    let range = ChangeSetRange {
        base: base_ref.to_string(),
        head: None,
    };
    let input = load_governance_input(repo_root, &range)?;
    let result = evaluate_release_governance(&input)?;
    if !result.releases() {
        println!(
            "No release required: the change set archives no OpenSpec change with intent patch, minor or major. No files changed."
        );
        return Ok(());
    }
    let version = &result.required_version;
    let notes = result.release_notes();

    let manifest_path = repo_root.join("Cargo.toml");
    let manifest = read(&manifest_path)?;
    let package_name = parse_cargo_package_name(&manifest)?;
    let mut written = Vec::new();

    let updated = set_cargo_toml_version(&manifest, version)?;
    write_if_changed(&manifest_path, &manifest, &updated, &mut written)?;

    let lock_path = repo_root.join("Cargo.lock");
    let lock = read(&lock_path)?;
    let updated = set_cargo_lock_version(&lock, &package_name, version)?;
    write_if_changed(&lock_path, &lock, &updated, &mut written)?;

    let changelog_path = repo_root.join("CHANGELOG.md");
    let changelog = if changelog_path.exists() {
        read(&changelog_path)?
    } else {
        String::new()
    };
    let updated = prepare_changelog(
        &changelog,
        &input.base_changelog,
        Some((version, &notes)),
        &today_utc_iso()?,
    );
    write_if_changed(&changelog_path, &changelog, &updated, &mut written)?;

    if written.is_empty() {
        println!("Release {version} already prepared. No files changed.");
    } else {
        println!(
            "Prepared release {version} ({} -> {}): wrote {}.",
            result.base_version,
            version,
            written.join(", ")
        );
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, CoreError> {
    fs::read_to_string(path).map_err(|err| {
        CoreError::new(
            FailureClass::Validation,
            format!("failed to read {}: {err}", path.display()),
        )
    })
}

fn write_if_changed(
    path: &Path,
    before: &str,
    after: &str,
    written: &mut Vec<String>,
) -> Result<(), CoreError> {
    if before == after {
        return Ok(());
    }
    fs::write(path, after).map_err(|err| {
        CoreError::new(
            FailureClass::Apply,
            format!("failed to write {}: {err}", path.display()),
        )
    })?;
    written.push(
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    Ok(())
}

fn today_utc_iso() -> Result<String, CoreError> {
    let today = OffsetDateTime::now_utc().date();
    let format = time::format_description::parse("[year]-[month]-[day]").map_err(|err| {
        CoreError::new(
            FailureClass::Apply,
            format!("failed to build date format: {err}"),
        )
    })?;
    today.format(&format).map_err(|err| {
        CoreError::new(
            FailureClass::Apply,
            format!("failed to render today's date: {err}"),
        )
    })
}
