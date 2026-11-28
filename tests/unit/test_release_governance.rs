use core_ops::core::release_governance::{
    archived_proposal_dir, bump_version, evaluate_release_governance, is_shipped_input,
    parse_cargo_version, parse_lock_version, parse_release_section, prepare_changelog,
    set_cargo_lock_version, set_cargo_toml_version, ArchivedProposal, GovernanceInput,
    GovernanceResult, GovernanceStatus, ReleaseIntent, RepoChange, RepoChangeKind,
};
use std::fs;
use std::path::{Path, PathBuf};

const KINDS: [RepoChangeKind; 4] = [
    RepoChangeKind::Added,
    RepoChangeKind::Modified,
    RepoChangeKind::Deleted,
    RepoChangeKind::Renamed,
];

const BASE_CHANGELOG: &str = "# Changelog\n\nHeader text.\n\n## [2.2.4] - 2026-05-07\n\n### Changed\n\n- Previous release\n\n## [2.2.3] - 2026-05-06\n\n### Changed\n\n- Older release\n";

fn change(path: &str, kind: RepoChangeKind) -> RepoChange {
    RepoChange {
        path: path.to_string(),
        previous_path: None,
        kind,
    }
}

fn proposal(intent: &str, note: Option<&str>) -> String {
    let mut text = format!("## Why\n\nBecause.\n\n## Release\n\n- Intent: {intent}\n");
    if let Some(note) = note {
        text.push_str(&format!("- Note: {note}\n"));
    }
    text
}

fn archived(dir: &str, intent: &str, note: Option<&str>) -> ArchivedProposal {
    ArchivedProposal {
        dir_name: dir.to_string(),
        contents: proposal(intent, note),
    }
}

fn changelog_with(version: &str, notes: &[&str]) -> String {
    let notes: Vec<String> = notes.iter().map(|n| n.to_string()).collect();
    prepare_changelog(
        BASE_CHANGELOG,
        BASE_CHANGELOG,
        Some((version, &notes)),
        "2026-12-03",
    )
}

fn input(
    changes: Vec<RepoChange>,
    proposals: Vec<ArchivedProposal>,
    head_version: &str,
    head_changelog: String,
) -> GovernanceInput {
    GovernanceInput {
        changes,
        archived_proposals: proposals,
        base_version: "2.2.4".to_string(),
        head_version: head_version.to_string(),
        head_lock_version: Some(head_version.to_string()),
        base_changelog: BASE_CHANGELOG.to_string(),
        head_changelog,
    }
}

fn evaluate(input: &GovernanceInput) -> GovernanceResult {
    evaluate_release_governance(input).expect("evaluate")
}

fn rules(result: &GovernanceResult) -> Vec<&'static str> {
    result.failures.iter().map(|failure| failure.rule).collect()
}

// --- Shipped inputs -------------------------------------------------------

#[test]
fn allowlisted_paths_are_shipped_inputs() {
    for path in [
        "src/cli/plan.rs",
        "src/main.rs",
        "build.rs",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "systemd/core-ops.service",
        "README.md",
        "LICENSE",
        "specs/016-source-repository-layout/skill/SKILL.md",
    ] {
        assert!(is_shipped_input(path), "{path} must be a shipped input");
    }
}

#[test]
fn planning_and_tooling_paths_are_not_shipped_inputs() {
    for path in [
        "openspec/changes/archive/2026-12-01-x/.openspec.yaml",
        "openspec/config.yaml",
        ".specify/scripts/bash/common.sh",
        ".claude/settings.json",
        "docs/development.md",
        "specs/011-semver-changelog-governance/spec.md",
        "specs/016-source-repository-layout/skill/README.md",
        "tests/integration/test_plan.rs",
        ".github/workflows/ci.yml",
        "CHANGELOG.md",
        "AGENTS.md",
        "examples/01-caddy-whoami/README.md",
        "flake.nix",
        "flake.lock",
    ] {
        assert!(
            !is_shipped_input(path),
            "{path} must not be a shipped input"
        );
    }
}

#[test]
fn non_shipped_changes_of_any_kind_need_no_release() {
    for kind in KINDS {
        for path in [
            "openspec/specs/x/spec.md",
            ".specify/templates/plan.md",
            ".claude/commands/x.md",
            "docs/x.md",
            "specs/099-x/spec.md",
            "tests/unit/x.rs",
            ".github/workflows/x.yml",
        ] {
            let mut c = change(path, kind);
            if kind == RepoChangeKind::Renamed {
                c.previous_path = Some(format!("{path}.old"));
            }
            let result = evaluate(&input(vec![c], vec![], "2.2.4", BASE_CHANGELOG.to_string()));
            assert_eq!(
                result.overall_status,
                GovernanceStatus::Passed,
                "{kind:?} {path}: {:?}",
                result.failures
            );
            assert!(result.shipped_inputs.is_empty());
        }
    }
}

#[test]
fn shipped_changes_of_any_kind_require_a_releasing_change() {
    for kind in KINDS {
        let mut c = change("src/cli/plan.rs", kind);
        if kind == RepoChangeKind::Renamed {
            c.previous_path = Some("src/cli/old_plan.rs".to_string());
        }
        let result = evaluate(&input(vec![c], vec![], "2.2.4", BASE_CHANGELOG.to_string()));
        assert_eq!(
            rules(&result),
            ["shipped_input_without_release"],
            "{kind:?}"
        );
        assert!(result.failures[0]
            .offenders
            .contains(&"src/cli/plan.rs".to_string()));
    }
}

#[test]
fn rename_out_of_a_shipped_directory_touches_a_shipped_input() {
    let c = RepoChange {
        path: "docs/lib.md".to_string(),
        previous_path: Some("src/lib.rs".to_string()),
        kind: RepoChangeKind::Renamed,
    };
    let result = evaluate(&input(vec![c], vec![], "2.2.4", BASE_CHANGELOG.to_string()));
    assert_eq!(result.shipped_inputs, ["src/lib.rs"]);
    assert_eq!(rules(&result), ["shipped_input_without_release"]);
}

#[test]
fn deleting_source_with_patch_intent_infers_no_higher_bump() {
    let result = evaluate(&input(
        vec![change("src/old.rs", RepoChangeKind::Deleted)],
        vec![archived(
            "2026-12-01-drop-old",
            "patch",
            Some("Drop old module"),
        )],
        "2.2.5",
        changelog_with("2.2.5", &["Drop old module"]),
    ));
    assert_eq!(
        result.overall_status,
        GovernanceStatus::Passed,
        "{:?}",
        result.failures
    );
    assert_eq!(result.required_version, "2.2.5");
}

/// Every `include_bytes!`/`include_str!` target under `src/` is compiled
/// into a shipped binary and must therefore be classified as shipped.
#[test]
fn every_embedded_file_is_a_shipped_input() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = Vec::new();
    collect_rust_files(&root.join("src"), &mut sources);
    let mut embedded = Vec::new();
    for source in &sources {
        let text = fs::read_to_string(source).expect("read source");
        for macro_name in ["include_bytes!(", "include_str!("] {
            for (index, _) in text.match_indices(macro_name) {
                let rest = &text[index + macro_name.len()..];
                let Some(start) = rest.find('"') else {
                    continue;
                };
                let rest = &rest[start + 1..];
                let Some(end) = rest.find('"') else { continue };
                let target = source.parent().unwrap().join(&rest[..end]);
                let resolved = normalize(&target);
                let relative = resolved
                    .strip_prefix(root)
                    .unwrap_or_else(|_| panic!("{} escapes the crate", resolved.display()))
                    .to_string_lossy()
                    .replace('\\', "/");
                embedded.push(relative);
            }
        }
    }
    assert!(
        !embedded.is_empty(),
        "expected at least the embedded SKILL.md"
    );
    for path in embedded {
        assert!(
            is_shipped_input(&path),
            "embedded file {path} is not classified as a shipped input"
        );
    }
}

fn collect_rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            collect_rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

// --- Release section ------------------------------------------------------

#[test]
fn well_formed_release_section() {
    let section = parse_release_section(&proposal("minor", Some("Add --source-repo to plan")))
        .expect("parse");
    assert_eq!(section.intent, ReleaseIntent::Minor);
    assert_eq!(section.note.as_deref(), Some("Add --source-repo to plan"));
}

#[test]
fn missing_release_section_is_rejected() {
    let err = parse_release_section("## Why\n\n- Intent: minor\n").unwrap_err();
    assert!(err.contains("`## Release`"), "{err}");
}

#[test]
fn unknown_intent_lists_accepted_values() {
    let err = parse_release_section(&proposal("breaking", Some("x"))).unwrap_err();
    for value in ["none", "patch", "minor", "major"] {
        assert!(err.contains(value), "{err}");
    }
}

#[test]
fn releasing_intent_without_note_is_rejected() {
    let err = parse_release_section(&proposal("patch", None)).unwrap_err();
    assert!(err.contains("Note"), "{err}");
    let err = parse_release_section(&proposal("patch", Some("  "))).unwrap_err();
    assert!(err.contains("Note"), "{err}");
}

#[test]
fn non_releasing_intent_without_note_is_accepted() {
    let section = parse_release_section(&proposal("none", None)).expect("parse");
    assert_eq!(section.intent, ReleaseIntent::None);
    assert_eq!(section.note, None);
}

#[test]
fn release_section_ends_at_the_next_heading() {
    let text = "## Release\n\n- Intent: none\n\n## Other\n\n- Note: not ours\n- Intent: major\n";
    let section = parse_release_section(text).expect("parse");
    assert_eq!(section.intent, ReleaseIntent::None);
    assert_eq!(section.note, None);
}

#[test]
fn invalid_release_section_fails_validation_and_names_the_change() {
    let mut bad = archived("2026-12-01-bad", "none", None);
    bad.contents = "## Why\n\nNo release section.\n".to_string();
    let result = evaluate(&input(
        vec![],
        vec![bad],
        "2.2.4",
        BASE_CHANGELOG.to_string(),
    ));
    assert_eq!(rules(&result), ["invalid_release_section"]);
    assert!(result.failures[0].message.contains("2026-12-01-bad"));
}

#[test]
fn proposal_only_change_counts_like_any_other() {
    let result = evaluate(&input(
        vec![
            change("Cargo.lock", RepoChangeKind::Modified),
            change(
                "openspec/changes/archive/2026-12-01-bump-deps/proposal.md",
                RepoChangeKind::Added,
            ),
            change(
                "openspec/changes/archive/2026-12-01-bump-deps/.openspec.yaml",
                RepoChangeKind::Added,
            ),
        ],
        vec![archived(
            "2026-12-01-bump-deps",
            "patch",
            Some("Bump dependencies"),
        )],
        "2.2.5",
        changelog_with("2.2.5", &["Bump dependencies"]),
    ));
    assert_eq!(
        result.overall_status,
        GovernanceStatus::Passed,
        "{:?}",
        result.failures
    );
    assert_eq!(result.highest_intent, Some(ReleaseIntent::Patch));
}

// --- Archived detection ---------------------------------------------------

#[test]
fn archive_detection_counts_adds_and_renames_into_archive_only() {
    let added = change(
        "openspec/changes/archive/2026-12-01-x/proposal.md",
        RepoChangeKind::Added,
    );
    assert_eq!(archived_proposal_dir(&added), Some("2026-12-01-x"));

    let moved = RepoChange {
        path: "openspec/changes/archive/2026-12-01-x/proposal.md".to_string(),
        previous_path: Some("openspec/changes/x/proposal.md".to_string()),
        kind: RepoChangeKind::Renamed,
    };
    assert_eq!(archived_proposal_dir(&moved), Some("2026-12-01-x"));

    let edited = change(
        "openspec/changes/archive/2026-12-01-x/proposal.md",
        RepoChangeKind::Modified,
    );
    assert_eq!(archived_proposal_dir(&edited), None);

    let renamed_within = RepoChange {
        path: "openspec/changes/archive/2026-12-02-x/proposal.md".to_string(),
        previous_path: Some("openspec/changes/archive/2026-12-01-x/proposal.md".to_string()),
        kind: RepoChangeKind::Renamed,
    };
    assert_eq!(archived_proposal_dir(&renamed_within), None);

    let active = change("openspec/changes/x/proposal.md", RepoChangeKind::Added);
    assert_eq!(archived_proposal_dir(&active), None);

    let nested = change(
        "openspec/changes/archive/2026-12-01-x/specs/proposal.md",
        RepoChangeKind::Added,
    );
    assert_eq!(archived_proposal_dir(&nested), None);
}

// --- Versions -------------------------------------------------------------

#[test]
fn bump_version_applies_intent() {
    assert_eq!(bump_version("2.2.4", ReleaseIntent::None).unwrap(), "2.2.4");
    assert_eq!(
        bump_version("2.2.4", ReleaseIntent::Patch).unwrap(),
        "2.2.5"
    );
    assert_eq!(
        bump_version("2.2.4", ReleaseIntent::Minor).unwrap(),
        "2.3.0"
    );
    assert_eq!(
        bump_version("2.2.4", ReleaseIntent::Major).unwrap(),
        "3.0.0"
    );
    assert!(bump_version("2.2", ReleaseIntent::Patch).is_err());
}

#[test]
fn highest_intent_wins() {
    let result = evaluate(&input(
        vec![change("src/a.rs", RepoChangeKind::Modified)],
        vec![
            archived("2026-12-01-add-x", "minor", Some("Add X")),
            archived("2026-12-02-fix-y", "patch", Some("Fix Y")),
        ],
        "2.3.0",
        changelog_with("2.3.0", &["Add X", "Fix Y"]),
    ));
    assert_eq!(result.required_version, "2.3.0");
    assert_eq!(
        result.overall_status,
        GovernanceStatus::Passed,
        "{:?}",
        result.failures
    );
}

#[test]
fn over_bumped_version_is_rejected() {
    let result = evaluate(&input(
        vec![change("src/a.rs", RepoChangeKind::Modified)],
        vec![archived("2026-12-01-fix", "patch", Some("Fix"))],
        "2.3.0",
        changelog_with("2.2.5", &["Fix"]),
    ));
    let failure = result
        .failures
        .iter()
        .find(|f| f.rule == "version_mismatch")
        .expect("mismatch");
    assert!(
        failure.message.contains("2.2.5") && failure.message.contains("2.3.0"),
        "{}",
        failure.message
    );
}

#[test]
fn under_bumped_version_is_rejected() {
    let result = evaluate(&input(
        vec![change("src/a.rs", RepoChangeKind::Modified)],
        vec![archived("2026-12-01-break", "major", Some("Break"))],
        "2.2.5",
        changelog_with("3.0.0", &["Break"]),
    ));
    let failure = result
        .failures
        .iter()
        .find(|f| f.rule == "version_mismatch")
        .expect("mismatch");
    assert!(
        failure.message.contains("3.0.0") && failure.message.contains("2.2.5"),
        "{}",
        failure.message
    );
}

#[test]
fn version_bump_without_releasing_intent_is_rejected() {
    for proposals in [vec![], vec![archived("2026-12-01-docs", "none", None)]] {
        let result = evaluate(&input(
            vec![],
            proposals,
            "2.2.5",
            BASE_CHANGELOG.to_string(),
        ));
        assert!(
            rules(&result).contains(&"version_change_without_release"),
            "{:?}",
            result.failures
        );
    }
}

#[test]
fn lockfile_out_of_sync_names_cargo_lock() {
    let mut i = input(
        vec![change("src/a.rs", RepoChangeKind::Modified)],
        vec![archived("2026-12-01-fix", "patch", Some("Fix"))],
        "2.2.5",
        changelog_with("2.2.5", &["Fix"]),
    );
    i.head_lock_version = Some("2.2.4".to_string());
    let result = evaluate(&i);
    assert_eq!(rules(&result), ["lockfile_version_mismatch"]);
    assert_eq!(result.failures[0].offenders, ["Cargo.lock"]);
}

#[test]
fn archiving_a_none_change_needs_no_bump() {
    let result = evaluate(&input(
        vec![
            RepoChange {
                path: "openspec/changes/archive/2026-12-01-x/proposal.md".to_string(),
                previous_path: Some("openspec/changes/x/proposal.md".to_string()),
                kind: RepoChangeKind::Renamed,
            },
            RepoChange {
                path: "openspec/changes/archive/2026-12-01-x/.openspec.yaml".to_string(),
                previous_path: Some("openspec/changes/x/.openspec.yaml".to_string()),
                kind: RepoChangeKind::Renamed,
            },
        ],
        vec![archived("2026-12-01-x", "none", None)],
        "2.2.4",
        BASE_CHANGELOG.to_string(),
    ));
    assert_eq!(
        result.overall_status,
        GovernanceStatus::Passed,
        "{:?}",
        result.failures
    );
    assert_eq!(result.required_version, "2.2.4");
}

// --- CHANGELOG ------------------------------------------------------------

#[test]
fn matching_changelog_section_passes() {
    let changelog = changelog_with("2.3.0", &["Add X", "Fix Y"]);
    assert!(changelog
        .contains("## [2.3.0] - 2026-12-03\n\n### Changed\n\n- Add X\n- Fix Y\n\n## [2.2.4]"));
    assert!(changelog.starts_with("# Changelog\n\nHeader text.\n\n## [2.3.0]"));
    let result = evaluate(&input(
        vec![],
        vec![
            archived("2026-12-02-fix-y", "patch", Some("Fix Y")),
            archived("2026-12-01-add-x", "minor", Some("Add X")),
        ],
        "2.3.0",
        changelog,
    ));
    assert_eq!(
        result.overall_status,
        GovernanceStatus::Passed,
        "{:?}",
        result.failures
    );
    assert_eq!(result.release_notes(), ["Add X", "Fix Y"]);
}

#[test]
fn missing_changelog_section_shows_expected_body() {
    let result = evaluate(&input(
        vec![],
        vec![archived("2026-12-01-add-x", "minor", Some("Add X"))],
        "2.3.0",
        BASE_CHANGELOG.to_string(),
    ));
    assert_eq!(rules(&result), ["changelog_section_mismatch"]);
    assert!(
        result.failures[0]
            .message
            .contains("### Changed\n\n- Add X"),
        "{}",
        result.failures[0].message
    );
}

#[test]
fn stale_changelog_bullets_are_rejected() {
    let result = evaluate(&input(
        vec![],
        vec![archived("2026-12-01-add-x", "minor", Some("Add X"))],
        "2.3.0",
        changelog_with("2.3.0", &["Something else"]),
    ));
    assert_eq!(rules(&result), ["changelog_section_mismatch"]);
}

#[test]
fn stale_section_from_previous_base_is_rejected_and_replaced_by_prepare() {
    // A rebase moved the base from 2.2.3 to 2.2.4; the PR still carries 2.2.4's
    // replacement candidate "2.2.5" although a minor intent now requires 2.3.0.
    let stale = changelog_with("2.2.5", &["Add X"]);
    let result = evaluate(&input(
        vec![],
        vec![archived("2026-12-01-add-x", "minor", Some("Add X"))],
        "2.3.0",
        stale.clone(),
    ));
    assert!(
        rules(&result).contains(&"changelog_unexpected_section"),
        "{:?}",
        result.failures
    );

    let notes = vec!["Add X".to_string()];
    let prepared = prepare_changelog(
        &stale,
        BASE_CHANGELOG,
        Some(("2.3.0", &notes)),
        "2026-12-04",
    );
    assert!(!prepared.contains("[2.2.5]"));
    assert_eq!(
        prepared,
        changelog_with("2.3.0", &["Add X"]).replace("2026-12-03", "2026-12-04")
    );
}

#[test]
fn rewritten_history_names_the_altered_section() {
    let edited = changelog_with("2.3.0", &["Add X"]).replace("- Previous release", "- Rewritten");
    let result = evaluate(&input(
        vec![],
        vec![archived("2026-12-01-add-x", "minor", Some("Add X"))],
        "2.3.0",
        edited,
    ));
    assert_eq!(rules(&result), ["changelog_history_rewritten"]);
    assert_eq!(result.failures[0].offenders, ["[2.2.4]"]);
}

#[test]
fn header_edits_are_allowed() {
    let edited = BASE_CHANGELOG.replace("Header text.", "New header text.");
    let result = evaluate(&input(vec![], vec![], "2.2.4", edited));
    assert_eq!(
        result.overall_status,
        GovernanceStatus::Passed,
        "{:?}",
        result.failures
    );
}

#[test]
fn new_section_without_release_is_rejected() {
    let result = evaluate(&input(
        vec![],
        vec![archived("2026-12-01-docs", "none", None)],
        "2.2.4",
        changelog_with("2.2.5", &["X"]),
    ));
    assert_eq!(rules(&result), ["changelog_unexpected_section"]);
}

#[test]
fn prepare_changelog_is_idempotent_and_preserves_date() {
    let notes = vec!["Add X".to_string()];
    let once = prepare_changelog(
        BASE_CHANGELOG,
        BASE_CHANGELOG,
        Some(("2.3.0", &notes)),
        "2026-12-03",
    );
    let twice = prepare_changelog(&once, BASE_CHANGELOG, Some(("2.3.0", &notes)), "2026-12-09");
    assert_eq!(once, twice);
}

#[test]
fn prepare_changelog_appends_when_there_is_no_previous_release() {
    let notes = vec!["First".to_string()];
    let base = "# Changelog\n";
    let once = prepare_changelog(base, base, Some(("0.1.0", &notes)), "2026-12-03");
    assert_eq!(
        once,
        "# Changelog\n\n## [0.1.0] - 2026-12-03\n\n### Changed\n\n- First\n"
    );
    let twice = prepare_changelog(&once, base, Some(("0.1.0", &notes)), "2026-12-04");
    assert_eq!(once, twice);
}

// --- Evaluation -----------------------------------------------------------

#[test]
fn multiple_failures_are_reported_together() {
    let result = evaluate(&input(
        vec![change("src/a.rs", RepoChangeKind::Modified)],
        vec![archived("2026-12-01-break", "major", Some("Break"))],
        "2.2.5",
        BASE_CHANGELOG.to_string(),
    ));
    let rules = rules(&result);
    assert!(rules.contains(&"version_mismatch"), "{rules:?}");
    assert!(rules.contains(&"changelog_section_mismatch"), "{rules:?}");
}

#[test]
fn legacy_fragment_is_rejected() {
    let result = evaluate(&input(
        vec![change("changes/fix-plan-output.md", RepoChangeKind::Added)],
        vec![],
        "2.2.4",
        BASE_CHANGELOG.to_string(),
    ));
    assert_eq!(rules(&result), ["legacy_release_fragment"]);
    assert!(result.failures[0].message.contains("`## Release`"));
    assert!(result.failures[0].message.contains("proposal.md"));
}

#[test]
fn deleting_legacy_fragments_is_allowed() {
    let result = evaluate(&input(
        vec![change("changes/README.md", RepoChangeKind::Deleted)],
        vec![],
        "2.2.4",
        BASE_CHANGELOG.to_string(),
    ));
    assert_eq!(
        result.overall_status,
        GovernanceStatus::Passed,
        "{:?}",
        result.failures
    );
}

// --- Manifest helpers -----------------------------------------------------

#[test]
fn parses_cargo_version_from_package_table_not_dependencies() {
    let contents = "[dependencies]\nsome-crate = { version = \"1.2.3\" }\n\n[package]\nname = \"fixture\"\nversion = \"0.6.0\"\n";
    assert_eq!(
        parse_cargo_version(contents).expect("parse version"),
        "0.6.0"
    );
}

#[test]
fn parse_cargo_version_fails_when_package_table_is_absent() {
    assert!(parse_cargo_version("[dependencies]\nfoo = \"1\"\n").is_err());
}

#[test]
fn set_cargo_toml_version_only_touches_the_package_version() {
    let contents = "[package]\nname = \"core-ops\"\nversion = \"2.2.4\"\n\n[dependencies]\nclap = { version = \"4.5.4\" }\n";
    let updated = set_cargo_toml_version(contents, "3.0.0").expect("set");
    assert_eq!(updated, contents.replace("2.2.4", "3.0.0"));
    assert_eq!(parse_cargo_version(&updated).unwrap(), "3.0.0");
}

#[test]
fn set_cargo_lock_version_only_touches_the_named_package() {
    let lock = "version = 4\n\n[[package]]\nname = \"clap\"\nversion = \"2.2.4\"\n\n[[package]]\nname = \"core-ops\"\nversion = \"2.2.4\"\ndependencies = [\n \"clap\",\n]\n";
    let updated = set_cargo_lock_version(lock, "core-ops", "3.0.0").expect("set");
    assert_eq!(
        parse_lock_version(&updated, "core-ops").as_deref(),
        Some("3.0.0")
    );
    assert_eq!(
        parse_lock_version(&updated, "clap").as_deref(),
        Some("2.2.4")
    );
    assert!(set_cargo_lock_version(lock, "missing", "1.0.0").is_err());
}
