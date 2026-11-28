use crate::core::errors::CoreError;
use crate::core::release_governance::{
    archived_proposal_dir, parse_cargo_package_name, parse_cargo_version, parse_lock_version,
    ArchivedProposal, GovernanceInput, RepoChange, RepoChangeKind,
};
use crate::core::types::FailureClass;
use std::fs;
use std::path::Path;
use std::process::Command;

/// The revisions a change set spans. `head == None` means the working tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeSetRange {
    pub base: String,
    pub head: Option<String>,
}

/// Resolve the range to validate:
/// - `--base-ref` and `--head-ref`: that commit range;
/// - `--base-ref` only: base against the working tree (untracked included);
/// - neither: the working tree against HEAD when dirty, else `HEAD~1..HEAD`.
pub fn resolve_range(
    repo_root: &Path,
    base_ref: Option<&str>,
    head_ref: Option<&str>,
) -> Result<ChangeSetRange, CoreError> {
    match (base_ref, head_ref) {
        (None, Some(_)) => Err(CoreError::new(
            FailureClass::Validation,
            "--head-ref requires --base-ref; provide both to validate a specific commit range",
        )),
        (Some(base), head) => Ok(ChangeSetRange {
            base: base.to_string(),
            head: head.map(str::to_string),
        }),
        (None, None) => {
            let dirty = !run_git(repo_root, &["diff", "--name-only", "HEAD"])?
                .trim()
                .is_empty()
                || !untracked_files(repo_root)?.is_empty();
            Ok(if dirty {
                ChangeSetRange {
                    base: "HEAD".to_string(),
                    head: None,
                }
            } else {
                ChangeSetRange {
                    base: "HEAD~1".to_string(),
                    head: Some("HEAD".to_string()),
                }
            })
        }
    }
}

pub fn load_governance_input(
    repo_root: &Path,
    range: &ChangeSetRange,
) -> Result<GovernanceInput, CoreError> {
    let changes = load_repo_changes(repo_root, range)?;

    let mut archived_proposals = Vec::new();
    for change in &changes {
        if let Some(dir_name) = archived_proposal_dir(change) {
            let contents = read_at(repo_root, range.head.as_deref(), &change.path)?
                .ok_or_else(|| missing(&change.path, range.head.as_deref()))?;
            archived_proposals.push(ArchivedProposal {
                dir_name: dir_name.to_string(),
                contents,
            });
        }
    }

    let base_manifest = read_at(repo_root, Some(&range.base), "Cargo.toml")?
        .ok_or_else(|| missing("Cargo.toml", Some(&range.base)))?;
    let head_manifest = read_at(repo_root, range.head.as_deref(), "Cargo.toml")?
        .ok_or_else(|| missing("Cargo.toml", range.head.as_deref()))?;
    let package_name = parse_cargo_package_name(&head_manifest)?;
    let head_lock_version = read_at(repo_root, range.head.as_deref(), "Cargo.lock")?
        .and_then(|lock| parse_lock_version(&lock, &package_name));

    Ok(GovernanceInput {
        changes,
        archived_proposals,
        base_version: parse_cargo_version(&base_manifest)?,
        head_version: parse_cargo_version(&head_manifest)?,
        head_lock_version,
        base_changelog: read_at(repo_root, Some(&range.base), "CHANGELOG.md")?.unwrap_or_default(),
        head_changelog: read_at(repo_root, range.head.as_deref(), "CHANGELOG.md")?
            .unwrap_or_default(),
    })
}

pub fn load_repo_changes(
    repo_root: &Path,
    range: &ChangeSetRange,
) -> Result<Vec<RepoChange>, CoreError> {
    let spec = match &range.head {
        Some(head) => format!("{}..{head}", range.base),
        None => range.base.clone(),
    };
    let mut changes = parse_name_status_output(&run_git(
        repo_root,
        &["diff", "--name-status", "--find-renames", &spec],
    )?);
    if range.head.is_none() {
        // Working-tree mode: new files not yet staged still belong to the
        // change set.
        changes.extend(
            untracked_files(repo_root)?
                .into_iter()
                .map(|path| RepoChange {
                    path,
                    previous_path: None,
                    kind: RepoChangeKind::Added,
                }),
        );
    }
    Ok(changes)
}

fn untracked_files(repo_root: &Path) -> Result<Vec<String>, CoreError> {
    Ok(
        run_git(repo_root, &["ls-files", "--others", "--exclude-standard"])?
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

fn parse_name_status_output(output: &str) -> Vec<RepoChange> {
    output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let parts = line.split('\t').collect::<Vec<_>>();
            let status = parts[0];
            if status.starts_with('R') {
                RepoChange {
                    previous_path: parts.get(1).map(|value| (*value).to_string()),
                    path: parts.get(2).unwrap_or(&"").to_string(),
                    kind: RepoChangeKind::Renamed,
                }
            } else {
                RepoChange {
                    previous_path: None,
                    path: parts.get(1).unwrap_or(&"").to_string(),
                    kind: match status.chars().next().unwrap_or('M') {
                        'A' => RepoChangeKind::Added,
                        'D' => RepoChangeKind::Deleted,
                        _ => RepoChangeKind::Modified,
                    },
                }
            }
        })
        .collect()
}

fn missing(path: &str, git_ref: Option<&str>) -> CoreError {
    CoreError::new(
        FailureClass::Validation,
        format!(
            "{path} not found at {}",
            git_ref.unwrap_or("the working tree")
        ),
    )
}

/// Read `relative_path` at `git_ref`, or from the working tree when `None`.
/// Returns `Ok(None)` when the file does not exist there.
pub fn read_at(
    repo_root: &Path,
    git_ref: Option<&str>,
    relative_path: &str,
) -> Result<Option<String>, CoreError> {
    let Some(git_ref) = git_ref else {
        let path = repo_root.join(relative_path);
        if !path.exists() {
            return Ok(None);
        }
        return fs::read_to_string(&path).map(Some).map_err(|err| {
            CoreError::new(
                FailureClass::Validation,
                format!("failed to read {}: {err}", path.display()),
            )
        });
    };

    // Resolve the ref first so a bad ref is an error, not a missing file.
    run_git(
        repo_root,
        &["rev-parse", "--verify", &format!("{git_ref}^{{commit}}")],
    )?;
    let object_ref = format!("{git_ref}:{relative_path}");
    if Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["cat-file", "-e", &object_ref])
        .output()
        .map_err(launch_error)?
        .status
        .success()
    {
        run_git(repo_root, &["show", &object_ref]).map(Some)
    } else {
        Ok(None)
    }
}

fn launch_error(err: std::io::Error) -> CoreError {
    CoreError::new(
        FailureClass::Validation,
        format!("failed to launch git: {err}"),
    )
}

fn run_git(repo_root: &Path, args: &[&str]) -> Result<String, CoreError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .output()
        .map_err(launch_error)?;

    if !output.status.success() {
        return Err(CoreError::new(
            FailureClass::Validation,
            format!(
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}
