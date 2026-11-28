use crate::integration::release_governance_support::{
    add_archived_change, failure_rules, head, init_repo, json, read_file, run_release,
    run_release_prepare, run_release_validate, stdout, write_file, BASE_CHANGELOG,
};
use std::process::Command;

fn snapshot(root: &std::path::Path) -> [String; 3] {
    ["Cargo.toml", "Cargo.lock", "CHANGELOG.md"].map(|path| read_file(root, path))
}

#[test]
fn preparing_a_release_writes_version_lock_and_changelog() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(repo.path(), "src/x.rs", "pub fn x() {}\n");
    add_archived_change(repo.path(), "2026-12-01-add-x", "minor", Some("Add X"));
    add_archived_change(repo.path(), "2026-12-02-fix-y", "patch", Some("Fix Y"));

    let output = run_release_prepare(repo.path(), &base);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(read_file(repo.path(), "Cargo.toml").contains("version = \"0.7.0\""));
    assert!(read_file(repo.path(), "Cargo.lock").contains("version = \"0.7.0\""));
    let changelog = read_file(repo.path(), "CHANGELOG.md");
    let section = changelog
        .split("## [0.7.0] - ")
        .nth(1)
        .expect("0.7.0 section");
    assert!(
        section[10..].starts_with("\n\n### Changed\n\n- Add X\n- Fix Y\n\n## [0.6.0]"),
        "{changelog}"
    );

    let output = run_release_validate(repo.path(), &base, true);
    assert!(output.status.success(), "{}", stdout(&output));
}

#[test]
fn prepare_output_builds_with_locked_lockfile() {
    let repo = init_repo();
    let base = head(repo.path());
    add_archived_change(repo.path(), "2026-12-01-add-x", "minor", Some("Add X"));
    write_file(repo.path(), "src/x.rs", "pub fn x() {}\n");
    assert!(run_release_prepare(repo.path(), &base).status.success());

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let target = tempfile::tempdir().expect("target dir");
    let output = Command::new(cargo)
        .current_dir(repo.path())
        .env("CARGO_TARGET_DIR", target.path())
        .args(["build", "--locked", "--offline", "--quiet"])
        .output()
        .expect("run cargo");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn prepare_is_idempotent() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(repo.path(), "src/x.rs", "pub fn x() {}\n");
    add_archived_change(repo.path(), "2026-12-01-add-x", "minor", Some("Add X"));
    assert!(run_release_prepare(repo.path(), &base).status.success());
    let first = snapshot(repo.path());

    let output = run_release_prepare(repo.path(), &base);
    assert!(output.status.success());
    assert!(
        stdout(&output).contains("No files changed"),
        "{}",
        stdout(&output)
    );
    assert_eq!(snapshot(repo.path()), first);
}

#[test]
fn prepare_preserves_the_date_of_a_matching_section() {
    let repo = init_repo();
    let base = head(repo.path());
    add_archived_change(repo.path(), "2026-12-01-add-x", "minor", Some("Add X"));
    assert!(run_release_prepare(repo.path(), &base).status.success());
    let changelog = read_file(repo.path(), "CHANGELOG.md");
    let dated = regex_free_replace_date(&changelog, "0.7.0", "1999-01-02");
    write_file(repo.path(), "CHANGELOG.md", &dated);

    assert!(run_release_prepare(repo.path(), &base).status.success());
    assert_eq!(read_file(repo.path(), "CHANGELOG.md"), dated);
}

fn regex_free_replace_date(changelog: &str, version: &str, date: &str) -> String {
    let marker = format!("## [{version}] - ");
    let start = changelog.find(&marker).expect("section") + marker.len();
    format!("{}{date}{}", &changelog[..start], &changelog[start + 10..])
}

#[test]
fn nothing_to_release_changes_nothing() {
    let repo = init_repo();
    let base = head(repo.path());
    add_archived_change(repo.path(), "2026-12-01-docs", "none", None);
    let before = snapshot(repo.path());

    let output = run_release_prepare(repo.path(), &base);
    assert!(output.status.success());
    assert!(
        stdout(&output).contains("No release required"),
        "{}",
        stdout(&output)
    );
    assert_eq!(snapshot(repo.path()), before);
}

#[test]
fn rewriting_history_names_the_altered_section() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(
        repo.path(),
        "CHANGELOG.md",
        &BASE_CHANGELOG.replace("- Baseline release", "- Rewritten"),
    );

    let output = run_release_validate(repo.path(), &base, true);
    assert!(!output.status.success());
    let parsed = json(&output);
    assert_eq!(failure_rules(&parsed), ["changelog_history_rewritten"]);
    assert_eq!(
        parsed["failures"][0]["offenders"],
        serde_json::json!(["[0.6.0]"])
    );
}

#[test]
fn missing_changelog_section_shows_the_expected_body() {
    let repo = init_repo();
    let base = head(repo.path());
    add_archived_change(repo.path(), "2026-12-01-add-x", "minor", Some("Add X"));
    crate::integration::release_governance_support::set_version(repo.path(), "0.7.0");

    let output = run_release_validate(repo.path(), &base, false);
    assert!(!output.status.success());
    let text = stdout(&output);
    assert!(text.contains("changelog_section_mismatch"), "{text}");
    assert!(
        text.contains("## [0.7.0] - <YYYY-MM-DD>") && text.contains("- Add X"),
        "{text}"
    );
}

#[test]
fn removed_subcommands_are_unknown() {
    let repo = init_repo();
    for subcommand in ["promote", "changelog"] {
        let output = run_release(repo.path(), &[subcommand]);
        assert_eq!(output.status.code(), Some(2), "{subcommand}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("unrecognized subcommand"), "{stderr}");
    }
}
