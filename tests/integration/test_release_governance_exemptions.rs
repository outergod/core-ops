use crate::integration::release_governance_support::{
    add_active_change, add_archived_change, commit_all, failure_rules, head, init_repo, json,
    run_git, run_release_validate, run_release_validate_with_head_ref, write_file,
};

#[test]
fn planning_and_tooling_files_only_pass_without_release() {
    let repo = init_repo();
    for path in [
        "openspec/specs/x/spec.md",
        ".specify/scripts/old.sh",
        ".claude/commands/old.md",
        "docs/rename-me.md",
        "specs/099-old/spec.md",
        "tests/old.rs",
        ".github/old.yml",
    ] {
        write_file(repo.path(), path, "old\n");
    }
    let base = commit_all(repo.path(), "tooling baseline");

    // Add, modify, delete and rename across every non-shipped area.
    write_file(repo.path(), "openspec/config.yaml", "schema: spec-driven\n");
    write_file(repo.path(), "openspec/specs/x/spec.md", "new\n");
    run_git(repo.path(), &["rm", "-q", ".specify/scripts/old.sh"]);
    run_git(
        repo.path(),
        &["mv", ".claude/commands/old.md", ".claude/commands/new.md"],
    );
    run_git(repo.path(), &["mv", "docs/rename-me.md", "docs/renamed.md"]);
    write_file(repo.path(), "specs/099-old/spec.md", "edited\n");
    write_file(repo.path(), "tests/new.rs", "// new\n");
    write_file(repo.path(), ".github/workflows/ci.yml", "name: CI\n");
    let head_ref = commit_all(repo.path(), "tooling only");

    let output = run_release_validate_with_head_ref(repo.path(), &base, &head_ref, true);
    let parsed = json(&output);
    assert!(output.status.success(), "{parsed}");
    assert_eq!(parsed["shipped_inputs"], serde_json::json!([]));
    assert_eq!(parsed["required_version"], "0.6.0");
}

#[test]
fn binary_file_in_non_shipped_path_passes() {
    let repo = init_repo();
    let base = head(repo.path());
    let path = repo.path().join("docs/diagram.png");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]).unwrap();

    let output = run_release_validate(repo.path(), &base, true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn archiving_a_none_change_in_its_own_change_set_needs_no_bump() {
    let repo = init_repo();
    add_active_change(repo.path(), "tidy-docs", "none", None);
    let base = commit_all(repo.path(), "propose tidy-docs");

    std::fs::create_dir_all(repo.path().join("openspec/changes/archive")).unwrap();
    run_git(
        repo.path(),
        &[
            "mv",
            "openspec/changes/tidy-docs",
            "openspec/changes/archive/2026-12-01-tidy-docs",
        ],
    );
    let head_ref = commit_all(repo.path(), "archive tidy-docs");

    let output = run_release_validate_with_head_ref(repo.path(), &base, &head_ref, true);
    let parsed = json(&output);
    assert!(output.status.success(), "{parsed}");
    assert_eq!(parsed["archived_changes"][0]["intent"], "none");
    assert_eq!(parsed["required_version"], "0.6.0");
}

#[test]
fn embedded_skill_document_is_a_shipped_input() {
    let repo = init_repo();
    let base = head(repo.path());
    write_file(
        repo.path(),
        "specs/016-source-repository-layout/skill/SKILL.md",
        "# Skill\n",
    );

    let output = run_release_validate(repo.path(), &base, true);
    assert!(!output.status.success());
    let parsed = json(&output);
    assert_eq!(failure_rules(&parsed), ["shipped_input_without_release"]);
    assert_eq!(
        parsed["shipped_inputs"],
        serde_json::json!(["specs/016-source-repository-layout/skill/SKILL.md"])
    );
}

#[test]
fn proposal_only_dependency_bump_releases_as_patch() {
    let repo = init_repo();
    let base = head(repo.path());
    // A Cargo.lock edit (dependency bump) is a shipped input.
    let lock = std::fs::read_to_string(repo.path().join("Cargo.lock")).unwrap();
    write_file(repo.path(), "Cargo.lock", &format!("{lock}\n"));
    add_archived_change(
        repo.path(),
        "2026-12-01-bump-deps",
        "patch",
        Some("Bump dependencies"),
    );

    let output = run_release_validate(repo.path(), &base, true);
    let parsed = json(&output);
    assert_eq!(parsed["releasing_changes"][0]["intent"], "patch");
    assert_eq!(parsed["required_version"], "0.6.1");
}
