use crate::integration::release_governance_support::{
    add_archived_change, failure_rules, head, init_repo, json, read_file, run_release_prepare,
    run_release_validate, set_version, write_file,
};

fn change_source(root: &std::path::Path) {
    write_file(
        root,
        "src/lib.rs",
        "pub fn baseline() -> &'static str { \"changed\" }\n",
    );
}

#[test]
fn highest_intent_wins() {
    let repo = init_repo();
    let base = head(repo.path());
    change_source(repo.path());
    add_archived_change(repo.path(), "2026-12-01-add-x", "minor", Some("Add X"));
    add_archived_change(repo.path(), "2026-12-02-fix-y", "patch", Some("Fix Y"));
    assert!(run_release_prepare(repo.path(), &base).status.success());

    let output = run_release_validate(repo.path(), &base, true);
    let parsed = json(&output);
    assert!(output.status.success(), "{parsed}");
    assert_eq!(parsed["required_version"], "0.7.0");
}

#[test]
fn over_bumped_version_is_rejected() {
    let repo = init_repo();
    let base = head(repo.path());
    change_source(repo.path());
    add_archived_change(repo.path(), "2026-12-01-fix", "patch", Some("Fix"));
    assert!(run_release_prepare(repo.path(), &base).status.success());
    set_version(repo.path(), "0.7.0");

    let output = run_release_validate(repo.path(), &base, true);
    assert!(!output.status.success());
    let parsed = json(&output);
    assert!(failure_rules(&parsed).contains(&"version_mismatch".to_string()));
    assert_eq!(parsed["required_version"], "0.6.1");
    assert_eq!(parsed["actual_version"], "0.7.0");
}

#[test]
fn under_bumped_version_is_rejected() {
    let repo = init_repo();
    let base = head(repo.path());
    change_source(repo.path());
    add_archived_change(repo.path(), "2026-12-01-break", "major", Some("Break"));
    assert!(run_release_prepare(repo.path(), &base).status.success());
    set_version(repo.path(), "0.6.1");

    let output = run_release_validate(repo.path(), &base, true);
    assert!(!output.status.success());
    let parsed = json(&output);
    assert!(failure_rules(&parsed).contains(&"version_mismatch".to_string()));
    assert_eq!(parsed["required_version"], "1.0.0");
    assert_eq!(parsed["actual_version"], "0.6.1");
}

#[test]
fn version_bump_without_releasing_intent_is_rejected() {
    let repo = init_repo();
    let base = head(repo.path());
    set_version(repo.path(), "0.6.1");
    add_archived_change(repo.path(), "2026-12-01-docs", "none", None);

    let output = run_release_validate(repo.path(), &base, true);
    assert!(!output.status.success());
    let rules = failure_rules(&json(&output));
    assert!(
        rules.contains(&"version_change_without_release".to_string()),
        "{rules:?}"
    );
}

#[test]
fn lockfile_out_of_sync_names_cargo_lock() {
    let repo = init_repo();
    let base = head(repo.path());
    change_source(repo.path());
    add_archived_change(repo.path(), "2026-12-01-fix", "patch", Some("Fix"));
    assert!(run_release_prepare(repo.path(), &base).status.success());
    let lock = read_file(repo.path(), "Cargo.lock").replace("0.6.1", "0.6.0");
    write_file(repo.path(), "Cargo.lock", &lock);

    let output = run_release_validate(repo.path(), &base, true);
    assert!(!output.status.success());
    let parsed = json(&output);
    assert_eq!(failure_rules(&parsed), ["lockfile_version_mismatch"]);
    assert_eq!(
        parsed["failures"][0]["offenders"],
        serde_json::json!(["Cargo.lock"])
    );
}

#[test]
fn deleting_source_declares_its_own_magnitude() {
    let repo = init_repo();
    write_file(repo.path(), "src/old.rs", "pub fn old() {}\n");
    crate::integration::release_governance_support::commit_all(repo.path(), "add old");
    let base = head(repo.path());
    std::fs::remove_file(repo.path().join("src/old.rs")).unwrap();
    add_archived_change(
        repo.path(),
        "2026-12-01-drop-old",
        "patch",
        Some("Drop old"),
    );
    assert!(run_release_prepare(repo.path(), &base).status.success());

    let output = run_release_validate(repo.path(), &base, true);
    let parsed = json(&output);
    assert!(output.status.success(), "{parsed}");
    assert_eq!(parsed["required_version"], "0.6.1");
}
