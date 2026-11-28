//! Pure release-governance model.
//!
//! A change set (the diff `base..HEAD`) releases when it archives OpenSpec
//! changes whose `proposal.md` declares a releasing intent in its
//! `## Release` section. Everything else (required version, CHANGELOG
//! section, failures) is derived from those intents. See
//! `openspec/specs/release-governance/spec.md`.

use crate::core::errors::CoreError;
use crate::core::types::FailureClass;
use serde::Serialize;

/// Files outside the shipped directories that a shipped binary embeds at
/// compile time. `tests/unit/test_release_governance.rs` scans `src/` for
/// `include_bytes!`/`include_str!` and fails if a target is missing here.
pub const EMBEDDED_SHIPPED_INPUTS: &[&str] = &["specs/016-source-repository-layout/skill/SKILL.md"];

const SHIPPED_FILES: &[&str] = &[
    "build.rs",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "README.md",
    "LICENSE",
];

const SHIPPED_DIRS: &[&str] = &["src/", "systemd/"];

const ARCHIVE_PREFIX: &str = "openspec/changes/archive/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseIntent {
    None,
    Patch,
    Minor,
    Major,
}

impl ReleaseIntent {
    pub const ACCEPTED: &'static str = "none, patch, minor, major";

    pub fn label(self) -> &'static str {
        match self {
            ReleaseIntent::None => "none",
            ReleaseIntent::Patch => "patch",
            ReleaseIntent::Minor => "minor",
            ReleaseIntent::Major => "major",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "none" => Some(ReleaseIntent::None),
            "patch" => Some(ReleaseIntent::Patch),
            "minor" => Some(ReleaseIntent::Minor),
            "major" => Some(ReleaseIntent::Major),
            _ => None,
        }
    }

    pub fn is_releasing(self) -> bool {
        self != ReleaseIntent::None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoChange {
    pub path: String,
    pub previous_path: Option<String>,
    pub kind: RepoChangeKind,
}

impl RepoChange {
    /// Every path this change touches: the destination, plus the source of
    /// a rename.
    pub fn touched_paths(&self) -> impl Iterator<Item = &str> {
        self.previous_path
            .as_deref()
            .into_iter()
            .chain(std::iter::once(self.path.as_str()))
    }
}

/// A `proposal.md` that the change set added under
/// `openspec/changes/archive/<dir>/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchivedProposal {
    pub dir_name: String,
    pub contents: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseSection {
    pub intent: ReleaseIntent,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GovernanceInput {
    pub changes: Vec<RepoChange>,
    pub archived_proposals: Vec<ArchivedProposal>,
    pub base_version: String,
    pub head_version: String,
    /// The root package version recorded in `Cargo.lock` at HEAD, if any.
    pub head_lock_version: Option<String>,
    pub base_changelog: String,
    pub head_changelog: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GovernanceStatus {
    Passed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArchivedChange {
    pub change: String,
    pub intent: Option<ReleaseIntent>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GovernanceFailure {
    pub rule: &'static str,
    pub message: String,
    pub offenders: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GovernanceResult {
    pub overall_status: GovernanceStatus,
    pub shipped_inputs: Vec<String>,
    pub archived_changes: Vec<ArchivedChange>,
    pub highest_intent: Option<ReleaseIntent>,
    pub base_version: String,
    pub required_version: String,
    pub actual_version: String,
    pub lockfile_version: Option<String>,
    pub failures: Vec<GovernanceFailure>,
}

impl GovernanceResult {
    /// Notes of the releasing changes, ordered by archive directory name.
    pub fn release_notes(&self) -> Vec<String> {
        self.archived_changes
            .iter()
            .filter(|change| change.intent.is_some_and(ReleaseIntent::is_releasing))
            .filter_map(|change| change.note.clone())
            .collect()
    }

    pub fn releases(&self) -> bool {
        self.highest_intent.is_some_and(ReleaseIntent::is_releasing)
    }
}

pub fn is_shipped_input(path: &str) -> bool {
    SHIPPED_FILES.contains(&path)
        || SHIPPED_DIRS.iter().any(|dir| path.starts_with(dir))
        || EMBEDDED_SHIPPED_INPUTS.contains(&path)
}

/// Returns the archive directory name when `change` adds a proposal under
/// `openspec/changes/archive/<dir>/proposal.md`. Renames count as adds
/// unless they originate inside the archive (design D9).
pub fn archived_proposal_dir(change: &RepoChange) -> Option<&str> {
    let counts = match change.kind {
        RepoChangeKind::Added => true,
        RepoChangeKind::Renamed => !change
            .previous_path
            .as_deref()
            .is_some_and(|prev| prev.starts_with(ARCHIVE_PREFIX)),
        RepoChangeKind::Modified | RepoChangeKind::Deleted => false,
    };
    if !counts {
        return None;
    }
    let rest = change.path.strip_prefix(ARCHIVE_PREFIX)?;
    let (dir, file) = rest.split_once('/')?;
    (file == "proposal.md" && !dir.is_empty()).then_some(dir)
}

fn is_legacy_fragment(change: &RepoChange) -> bool {
    change.kind != RepoChangeKind::Deleted && change.path.starts_with("changes/")
}

/// Parse the `## Release` section of a proposal.
pub fn parse_release_section(proposal: &str) -> Result<ReleaseSection, String> {
    let mut lines = proposal
        .lines()
        .skip_while(|line| line.trim() != "## Release");
    if lines.next().is_none() {
        return Err("proposal.md has no `## Release` section".to_string());
    }
    let mut intent = None;
    let mut note = None;
    for line in lines.take_while(|line| !line.starts_with("# ") && !line.starts_with("## ")) {
        let item = line.trim().trim_start_matches(['-', '*']).trim_start();
        if let Some(value) = item.strip_prefix("Intent:") {
            intent = Some(value.trim().to_string());
        } else if let Some(value) = item.strip_prefix("Note:") {
            note = Some(value.trim().to_string());
        }
    }
    let raw = intent.ok_or("`## Release` section has no `Intent:` line")?;
    let intent = ReleaseIntent::parse(&raw).ok_or_else(|| {
        format!(
            "unknown release intent `{raw}`; accepted values: {}",
            ReleaseIntent::ACCEPTED
        )
    })?;
    let note = note.filter(|note| !note.is_empty());
    if intent.is_releasing() && note.is_none() {
        return Err(format!(
            "intent `{}` requires a non-empty `Note:` line",
            intent.label()
        ));
    }
    Ok(ReleaseSection { intent, note })
}

pub fn parse_semver_triplet(version: &str) -> Result<(u64, u64, u64), CoreError> {
    let invalid = || {
        CoreError::new(
            FailureClass::Validation,
            format!("invalid semantic version: {version}"),
        )
    };
    let mut parts = version.split('.');
    let mut next = || -> Result<u64, CoreError> {
        let part = parts.next().ok_or_else(invalid)?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        part.parse().map_err(|_| invalid())
    };
    let triplet = (next()?, next()?, next()?);
    if parts.next().is_some() {
        return Err(invalid());
    }
    Ok(triplet)
}

pub fn bump_version(base: &str, intent: ReleaseIntent) -> Result<String, CoreError> {
    let (major, minor, patch) = parse_semver_triplet(base)?;
    let (major, minor, patch) = match intent {
        ReleaseIntent::None => (major, minor, patch),
        ReleaseIntent::Patch => (major, minor, patch + 1),
        ReleaseIntent::Minor => (major, minor + 1, 0),
        ReleaseIntent::Major => (major + 1, 0, 0),
    };
    Ok(format!("{major}.{minor}.{patch}"))
}

fn parse_manifest(contents: &str) -> Result<toml::Value, CoreError> {
    toml::from_str(contents).map_err(|err| {
        CoreError::new(
            FailureClass::Validation,
            format!("failed to parse Cargo.toml: {err}"),
        )
    })
}

fn package_field(manifest: &toml::Value, field: &str) -> Result<String, CoreError> {
    manifest
        .get("package")
        .and_then(|pkg| pkg.get(field))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| {
            CoreError::new(
                FailureClass::Validation,
                format!("unable to locate package {field} in Cargo.toml"),
            )
        })
}

pub fn parse_cargo_version(contents: &str) -> Result<String, CoreError> {
    let version = package_field(&parse_manifest(contents)?, "version")?;
    parse_semver_triplet(&version)?;
    Ok(version)
}

pub fn parse_cargo_package_name(contents: &str) -> Result<String, CoreError> {
    package_field(&parse_manifest(contents)?, "name")
}

/// The version `Cargo.lock` records for package `name`, if present.
pub fn parse_lock_version(lock: &str, name: &str) -> Option<String> {
    let lock: toml::Value = toml::from_str(lock).ok()?;
    lock.get("package")?
        .as_array()?
        .iter()
        .find(|pkg| pkg.get("name").and_then(|n| n.as_str()) == Some(name))?
        .get("version")?
        .as_str()
        .map(str::to_string)
}

/// Rewrite the `[package]` version line of a Cargo manifest.
pub fn set_cargo_toml_version(contents: &str, version: &str) -> Result<String, CoreError> {
    let mut in_package = false;
    let mut done = false;
    let lines = contents
        .split_inclusive('\n')
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_package = trimmed == "[package]";
            } else if in_package && !done && is_key_line(trimmed, "version") {
                done = true;
                return replace_quoted_value(line, version);
            }
            line.to_string()
        })
        .collect::<String>();
    if !done {
        return Err(CoreError::new(
            FailureClass::Validation,
            "unable to locate package version in Cargo.toml",
        ));
    }
    Ok(lines)
}

/// Rewrite the version of package `name` in a `Cargo.lock`.
pub fn set_cargo_lock_version(
    contents: &str,
    name: &str,
    version: &str,
) -> Result<String, CoreError> {
    let name_line = format!("name = \"{name}\"");
    let mut in_target = false;
    let mut done = false;
    let lines = contents
        .split_inclusive('\n')
        .map(|line| {
            let trimmed = line.trim();
            if trimmed == "[[package]]" {
                in_target = false;
            } else if trimmed == name_line {
                in_target = true;
            } else if in_target && !done && is_key_line(trimmed, "version") {
                done = true;
                return replace_quoted_value(line, version);
            }
            line.to_string()
        })
        .collect::<String>();
    if !done {
        return Err(CoreError::new(
            FailureClass::Validation,
            format!("Cargo.lock has no entry for package {name}"),
        ));
    }
    Ok(lines)
}

fn is_key_line(trimmed: &str, key: &str) -> bool {
    trimmed
        .strip_prefix(key)
        .is_some_and(|rest| rest.trim_start().starts_with('='))
}

fn replace_quoted_value(line: &str, value: &str) -> String {
    let (Some(open), Some(close)) = (line.find('"'), line.rfind('"')) else {
        return line.to_string();
    };
    if open == close {
        return line.to_string();
    }
    format!("{}\"{value}\"{}", &line[..open], &line[close + 1..])
}

/// A `## ` section of `CHANGELOG.md`, spanning from its heading to the next
/// `## ` heading (exclusive).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangelogSection {
    /// `Some(version)` for `## [x.y.z] ...` release sections.
    pub version: Option<String>,
    pub heading: String,
    pub start: usize,
    pub end: usize,
}

impl ChangelogSection {
    pub fn text<'a>(&self, contents: &'a str) -> &'a str {
        &contents[self.start..self.end]
    }

    pub fn body<'a>(&self, contents: &'a str) -> &'a str {
        &contents[self.start + self.heading.len()..self.end]
    }
}

pub fn parse_changelog_sections(contents: &str) -> Vec<ChangelogSection> {
    let mut sections: Vec<ChangelogSection> = Vec::new();
    let mut offset = 0;
    for line in contents.split_inclusive('\n') {
        if line.starts_with("## ") {
            if let Some(last) = sections.last_mut() {
                last.end = offset;
            }
            let heading = line.trim_end_matches('\n').trim_end_matches('\r');
            let version = heading
                .strip_prefix("## [")
                .and_then(|rest| rest.split_once(']'))
                .map(|(version, _)| version)
                .filter(|version| parse_semver_triplet(version).is_ok())
                .map(str::to_string);
            sections.push(ChangelogSection {
                version,
                heading: heading.to_string(),
                start: offset,
                end: contents.len(),
            });
        }
        offset += line.len();
    }
    sections
}

pub fn render_release_body(notes: &[String]) -> String {
    let mut body = String::from("\n\n### Changed\n\n");
    for note in notes {
        body.push_str("- ");
        body.push_str(note);
        body.push('\n');
    }
    body.push('\n');
    body
}

fn release_heading_date<'a>(heading: &'a str, version: &str) -> Option<&'a str> {
    let date = heading.strip_prefix(&format!("## [{version}] - "))?;
    let bytes = date.as_bytes();
    let well_formed = bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
    well_formed.then_some(date)
}

fn body_matches(actual: &str, expected: &str) -> bool {
    actual.trim() == expected.trim()
}

fn release_versions(contents: &str) -> Vec<String> {
    parse_changelog_sections(contents)
        .into_iter()
        .filter_map(|section| section.version)
        .collect()
}

/// Produce the CHANGELOG with the derived release section, replacing every
/// release section that is new relative to `base` (stale sections left by a
/// rebase). The date of an existing matching section is preserved; otherwise
/// `today` is used. With `release == None`, only stale sections are removed.
pub fn prepare_changelog(
    head: &str,
    base: &str,
    release: Option<(&str, &[String])>,
    today: &str,
) -> String {
    let base_versions = release_versions(base);
    let sections = parse_changelog_sections(head);
    let mut date = today.to_string();
    let mut output = String::new();
    let mut cursor = 0;
    let mut insert_at = None;
    for section in &sections {
        let Some(version) = section.version.as_deref() else {
            continue;
        };
        if base_versions.iter().any(|v| v == version) {
            insert_at.get_or_insert(output.len() + section.start - cursor);
            continue;
        }
        if let Some((required, notes)) = release {
            if version == required && body_matches(section.body(head), &render_release_body(notes))
            {
                if let Some(existing) = release_heading_date(&section.heading, version) {
                    date = existing.to_string();
                }
            }
        }
        output.push_str(&head[cursor..section.start]);
        cursor = section.end;
    }
    output.push_str(&head[cursor..]);

    let Some((required, notes)) = release else {
        return output;
    };
    let mut rendered = format!("## [{required}] - {date}{}", render_release_body(notes));
    let at = match insert_at {
        Some(at) => at,
        None => {
            // No previous release: append, keeping one blank line before it
            // and a single trailing newline.
            rendered.truncate(rendered.trim_end().len());
            rendered.push('\n');
            let trimmed = output.trim_end().len();
            output.truncate(trimmed);
            if !output.is_empty() {
                output.push_str("\n\n");
            }
            output.len()
        }
    };
    output.insert_str(at, &rendered);
    output
}

fn check_changelog(
    input: &GovernanceInput,
    required_version: &str,
    notes: &[String],
    releases: bool,
    failures: &mut Vec<GovernanceFailure>,
) {
    let base = &input.base_changelog;
    let head = &input.head_changelog;
    let base_sections = parse_changelog_sections(base);
    let head_sections = parse_changelog_sections(head);
    let head_releases: Vec<_> = head_sections
        .iter()
        .filter(|section| section.version.is_some())
        .collect();

    let altered: Vec<String> = base_sections
        .iter()
        .filter_map(|section| {
            let version = section.version.as_deref()?;
            let unchanged = head_releases.iter().any(|candidate| {
                candidate.version.as_deref() == Some(version)
                    && candidate.text(head).trim_end() == section.text(base).trim_end()
            });
            (!unchanged).then(|| format!("[{version}]"))
        })
        .collect();
    if !altered.is_empty() {
        failures.push(GovernanceFailure {
            rule: "changelog_history_rewritten",
            message: "CHANGELOG.md release sections from previous releases must not change"
                .to_string(),
            offenders: altered,
        });
    }

    let base_versions: Vec<&str> = base_sections
        .iter()
        .filter_map(|section| section.version.as_deref())
        .collect();
    let new_sections: Vec<(usize, &&ChangelogSection)> = head_releases
        .iter()
        .enumerate()
        .filter(|(_, section)| !base_versions.contains(&section.version.as_deref().unwrap_or("")))
        .collect();

    let unexpected: Vec<String> = new_sections
        .iter()
        .filter(|(_, section)| !releases || section.version.as_deref() != Some(required_version))
        .map(|(_, section)| section.heading.clone())
        .collect();
    if !unexpected.is_empty() {
        failures.push(GovernanceFailure {
            rule: "changelog_unexpected_section",
            message: if releases {
                format!("CHANGELOG.md has release sections other than [{required_version}] that are new in this change set (stale after a rebase?); re-run `core-ops-release prepare`")
            } else {
                "CHANGELOG.md gains a release section, but the change set archives no releasing change".to_string()
            },
            offenders: unexpected,
        });
    }

    if !releases {
        return;
    }
    let expected_body = render_release_body(notes);
    let expected = format!(
        "## [{required_version}] - <YYYY-MM-DD>\n{}",
        expected_body.trim_end()
    );
    let matching: Vec<_> = new_sections
        .iter()
        .filter(|(_, section)| section.version.as_deref() == Some(required_version))
        .collect();
    let problem = match matching.as_slice() {
        [] => Some(format!("CHANGELOG.md has no [{required_version}] section")),
        [(index, section)] => {
            if release_heading_date(&section.heading, required_version).is_none() {
                Some(format!(
                    "CHANGELOG.md heading `{}` must read `## [{required_version}] - YYYY-MM-DD`",
                    section.heading
                ))
            } else if !body_matches(section.body(head), &expected_body) {
                Some(format!(
                    "CHANGELOG.md [{required_version}] section does not match the archived release notes"
                ))
            } else if *index != 0 {
                Some(format!(
                    "CHANGELOG.md [{required_version}] section must be placed above all previous release sections"
                ))
            } else {
                None
            }
        }
        _ => Some(format!(
            "CHANGELOG.md has more than one [{required_version}] section"
        )),
    };
    if let Some(problem) = problem {
        failures.push(GovernanceFailure {
            rule: "changelog_section_mismatch",
            message: format!("{problem}; expected:\n{expected}"),
            offenders: vec!["CHANGELOG.md".to_string()],
        });
    }
}

/// Evaluate a change set. Every rule runs; all failures are collected.
pub fn evaluate_release_governance(input: &GovernanceInput) -> Result<GovernanceResult, CoreError> {
    let mut failures = Vec::new();

    let legacy: Vec<String> = input
        .changes
        .iter()
        .filter(|change| is_legacy_fragment(change))
        .map(|change| change.path.clone())
        .collect();
    if !legacy.is_empty() {
        failures.push(GovernanceFailure {
            rule: "legacy_release_fragment",
            message: "release fragments under changes/ are retired; declare release intent in the `## Release` section of an OpenSpec change's proposal.md".to_string(),
            offenders: legacy,
        });
    }

    let mut shipped_inputs: Vec<String> = input
        .changes
        .iter()
        .flat_map(RepoChange::touched_paths)
        .filter(|path| is_shipped_input(path))
        .map(str::to_string)
        .collect();
    shipped_inputs.sort();
    shipped_inputs.dedup();

    let mut proposals: Vec<&ArchivedProposal> = input.archived_proposals.iter().collect();
    proposals.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));
    let mut archived_changes = Vec::new();
    for proposal in proposals {
        match parse_release_section(&proposal.contents) {
            Ok(section) => archived_changes.push(ArchivedChange {
                change: proposal.dir_name.clone(),
                intent: Some(section.intent),
                note: section.note,
            }),
            Err(reason) => {
                failures.push(GovernanceFailure {
                    rule: "invalid_release_section",
                    message: format!("{}: {reason}", proposal.dir_name),
                    offenders: vec![format!("{ARCHIVE_PREFIX}{}/proposal.md", proposal.dir_name)],
                });
                archived_changes.push(ArchivedChange {
                    change: proposal.dir_name.clone(),
                    intent: None,
                    note: None,
                });
            }
        }
    }

    let highest_intent = archived_changes.iter().filter_map(|c| c.intent).max();
    let releases = highest_intent.is_some_and(ReleaseIntent::is_releasing);
    let required_version = bump_version(
        &input.base_version,
        highest_intent.unwrap_or(ReleaseIntent::None),
    )?;

    if !shipped_inputs.is_empty() && !releases {
        failures.push(GovernanceFailure {
            rule: "shipped_input_without_release",
            message: "shipped inputs changed, but no OpenSpec change with intent patch, minor or major is archived in this change set; archive the change (`openspec archive <name>`) before merge — active changes do not count".to_string(),
            offenders: shipped_inputs.clone(),
        });
    }

    if input.head_version != required_version {
        if releases {
            failures.push(GovernanceFailure {
                rule: "version_mismatch",
                message: format!(
                    "Cargo.toml version must be {required_version} (base {} bumped by {}), found {}",
                    input.base_version,
                    highest_intent.map(ReleaseIntent::label).unwrap_or("none"),
                    input.head_version
                ),
                offenders: vec!["Cargo.toml".to_string()],
            });
        } else {
            failures.push(GovernanceFailure {
                rule: "version_change_without_release",
                message: format!(
                    "Cargo.toml version changed from {} to {}; a version change requires a releasing change (intent patch, minor or major)",
                    input.base_version, input.head_version
                ),
                offenders: vec!["Cargo.toml".to_string()],
            });
        }
    }

    if input.head_lock_version.as_deref() != Some(required_version.as_str()) {
        failures.push(GovernanceFailure {
            rule: "lockfile_version_mismatch",
            message: format!(
                "Cargo.lock must record package version {required_version}, found {}",
                input.head_lock_version.as_deref().unwrap_or("no entry")
            ),
            offenders: vec!["Cargo.lock".to_string()],
        });
    }

    let notes: Vec<String> = archived_changes
        .iter()
        .filter(|change| change.intent.is_some_and(ReleaseIntent::is_releasing))
        .filter_map(|change| change.note.clone())
        .collect();
    check_changelog(input, &required_version, &notes, releases, &mut failures);

    Ok(GovernanceResult {
        overall_status: if failures.is_empty() {
            GovernanceStatus::Passed
        } else {
            GovernanceStatus::Failed
        },
        shipped_inputs,
        archived_changes,
        highest_intent,
        base_version: input.base_version.clone(),
        required_version,
        actual_version: input.head_version.clone(),
        lockfile_version: input.head_lock_version.clone(),
        failures,
    })
}
