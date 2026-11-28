use crate::integration::release_governance_support::{
    add_active_change, add_archived_change, commit_all, failure_rules, head, init_repo, json,
    run_git, run_release, run_release_prepare, run_release_validate,
    run_release_validate_with_head_ref, stdout, write_file,
};

#[test]
fn head_ref_without_base_ref_is_rejected() {
    let repo = init_repo();
    let root = repo.path().to_str().unwrap();
    let output = run_release(
        repo.path(),
        &["validate", "--repo-root", root, "--head-ref", "HEAD"],
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--head-ref requires --base-ref"),
        "got: {stderr}"
    );
}

#[test]
fn source_change_without_releasing_change_lists_the_path() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(
        repo.path(),
        "src/lib.rs",
        "pub fn baseline() -> &'static str { \"changed\" }\n",
    );

    let output = run_release_validate(repo.path(), &base, false);
    assert!(!output.status.success());
    let text = stdout(&output);
    assert!(text.contains("shipped_input_without_release"), "{text}");
    assert!(text.contains("src/lib.rs"), "{text}");
}

#[test]
fn active_change_does_not_count() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(
        repo.path(),
        "src/lib.rs",
        "pub fn baseline() -> &'static str { \"changed\" }\n",
    );
    add_active_change(repo.path(), "add-x", "minor", Some("Add X"));

    let output = run_release_validate(repo.path(), &base, true);
    assert!(!output.status.success());
    let parsed = json(&output);
    assert_eq!(failure_rules(&parsed), ["shipped_input_without_release"]);
    let message = parsed["failures"][0]["message"].as_str().unwrap();
    assert!(message.contains("archive"), "{message}");
}

#[test]
fn previously_archived_change_does_not_count_again() {
    let repo = init_repo();
    add_archived_change(repo.path(), "2026-12-01-add-x", "minor", Some("Add X"));
    commit_all(repo.path(), "archive add-x on the base");
    let base = head(repo.path());

    write_file(repo.path(), "docs/note.md", "# note\n");
    let output = run_release_validate(repo.path(), &base, true);
    let parsed = json(&output);
    assert!(output.status.success(), "{parsed}");
    assert_eq!(parsed["required_version"], "0.6.0");
    assert_eq!(parsed["archived_changes"], serde_json::json!([]));
}

#[test]
fn change_renamed_into_archive_in_its_own_commit_is_detected() {
    let repo = init_repo();
    let base = head(repo.path());
    add_active_change(repo.path(), "add-x", "minor", Some("Add X"));
    write_file(repo.path(), "src/x.rs", "pub fn x() {}\n");
    commit_all(repo.path(), "propose and implement add-x");

    std::fs::create_dir_all(repo.path().join("openspec/changes/archive")).unwrap();
    run_git(
        repo.path(),
        &[
            "mv",
            "openspec/changes/add-x",
            "openspec/changes/archive/2026-12-01-add-x",
        ],
    );
    run_git(repo.path(), &["commit", "-m", "archive add-x"]);
    let renames = run_git(
        repo.path(),
        &[
            "diff",
            "--name-status",
            "--find-renames",
            &format!("{base}..HEAD"),
        ],
    );
    assert!(
        renames.contains("openspec/changes/archive/2026-12-01-add-x/proposal.md"),
        "{renames}"
    );

    let output = run_release_prepare(repo.path(), &base);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let head_ref = commit_all(repo.path(), "prepare release");

    let output = run_release_validate_with_head_ref(repo.path(), &base, &head_ref, true);
    let parsed = json(&output);
    assert!(output.status.success(), "{parsed}");
    assert_eq!(parsed["archived_changes"][0]["change"], "2026-12-01-add-x");
    assert_eq!(parsed["required_version"], "0.7.0");
}

#[test]
fn untracked_working_tree_files_are_excluded_from_ref_to_ref_validation() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(repo.path(), "docs/note.md", "# note\n");
    let head_ref = commit_all(repo.path(), "add docs note");

    // Not committed: must not leak into the base..head range.
    write_file(repo.path(), "src/untracked.rs", "pub fn x() {}\n");

    let output = run_release_validate_with_head_ref(repo.path(), &base, &head_ref, true);
    let parsed = json(&output);
    assert!(output.status.success(), "{parsed}");
    assert_eq!(parsed["shipped_inputs"], serde_json::json!([]));
}

#[test]
fn head_ref_contents_take_precedence_over_working_tree() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(
        repo.path(),
        "src/lib.rs",
        "pub fn baseline() -> &'static str { \"changed\" }\n",
    );
    let head_ref = commit_all(repo.path(), "change src without release");

    // Release bookkeeping in the working tree only.
    add_archived_change(repo.path(), "2026-12-01-fix", "patch", Some("Fix"));
    let output = run_release_prepare(repo.path(), &base);
    assert!(output.status.success());

    let output = run_release_validate_with_head_ref(repo.path(), &base, &head_ref, false);
    assert!(!output.status.success(), "{}", stdout(&output));
}

#[test]
fn json_output_carries_the_full_evaluation() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(
        repo.path(),
        "src/lib.rs",
        "pub fn baseline() -> &'static str { \"changed\" }\n",
    );
    write_file(repo.path(), "docs/note.md", "# docs\n");
    add_archived_change(
        repo.path(),
        "2026-12-01-fix",
        "patch",
        Some("Fix the thing"),
    );
    assert!(run_release_prepare(repo.path(), &base).status.success());

    let output = run_release_validate(repo.path(), &base, true);
    let parsed = json(&output);
    assert!(output.status.success(), "{parsed}");
    assert_eq!(parsed["view_kind"], "release_governance");
    assert_eq!(parsed["overall_status"], "passed");
    assert_eq!(
        parsed["shipped_inputs"],
        serde_json::json!(["Cargo.lock", "Cargo.toml", "src/lib.rs"])
    );
    assert_eq!(
        parsed["releasing_changes"],
        serde_json::json!([{"change": "2026-12-01-fix", "intent": "patch", "note": "Fix the thing"}])
    );
    assert_eq!(parsed["highest_intent"], "patch");
    assert_eq!(parsed["base_version"], "0.6.0");
    assert_eq!(parsed["required_version"], "0.6.1");
    assert_eq!(parsed["actual_version"], "0.6.1");
    assert_eq!(parsed["lockfile_version"], "0.6.1");
    assert_eq!(parsed["failures"], serde_json::json!([]));
}

#[test]
fn multiple_failures_are_reported_together() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(
        repo.path(),
        "src/lib.rs",
        "pub fn baseline() -> &'static str { \"changed\" }\n",
    );
    add_archived_change(
        repo.path(),
        "2026-12-01-break",
        "major",
        Some("Break things"),
    );
    crate::integration::release_governance_support::set_version(repo.path(), "0.6.1");

    let output = run_release_validate(repo.path(), &base, true);
    assert!(!output.status.success());
    let rules = failure_rules(&json(&output));
    assert!(rules.contains(&"version_mismatch".to_string()), "{rules:?}");
    assert!(
        rules.contains(&"changelog_section_mismatch".to_string()),
        "{rules:?}"
    );
}

#[test]
fn legacy_fragment_is_rejected() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(
        repo.path(),
        "changes/fix-plan-output.md",
        "---\nchange_id: fix-plan-output\nrelease_intent: patch\nsummary: Fix\n---\n",
    );

    let output = run_release_validate(repo.path(), &base, true);
    assert!(!output.status.success());
    let parsed = json(&output);
    assert_eq!(failure_rules(&parsed), ["legacy_release_fragment"]);
    let message = parsed["failures"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("`## Release`") && message.contains("proposal.md"),
        "{message}"
    );
}

#[test]
fn invalid_release_section_names_the_change() {
    let repo = init_repo();
    let base = head(repo.path());
    add_archived_change(repo.path(), "2026-12-01-bad", "breaking", Some("x"));

    let output = run_release_validate(repo.path(), &base, false);
    assert!(!output.status.success());
    let text = stdout(&output);
    assert!(
        text.contains("invalid_release_section") && text.contains("2026-12-01-bad"),
        "{text}"
    );
    assert!(text.contains("none, patch, minor, major"), "{text}");
}
