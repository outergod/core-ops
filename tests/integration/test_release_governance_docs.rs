use std::fs;
use std::path::Path;

fn read(relative: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(relative))
        .unwrap_or_else(|err| panic!("read {relative}: {err}"))
}

#[test]
fn contributor_docs_describe_proposal_release_flow() {
    for doc in ["AGENTS.md", "docs/development.md"] {
        let contents = read(doc);
        for snippet in [
            "## Release",
            "Intent: none",
            "Note",
            "skip_specs: true",
            "openspec archive <name>",
            "core-ops-release -- prepare --base-ref",
            "core-ops-release -- validate --base-ref",
            "shipped input",
        ] {
            assert!(contents.contains(snippet), "{doc} is missing: {snippet}");
        }
        for retired in [
            "changes/<",
            "release_preparation",
            "core-ops-release -- promote",
            "core-ops-release -- changelog",
            "core-ops-release:start",
            "APP_PRIVATE_KEY",
        ] {
            assert!(
                !contents.contains(retired),
                "{doc} still mentions: {retired}"
            );
        }
    }
}

#[test]
fn claude_md_imports_agents_md() {
    assert_eq!(read("CLAUDE.md").trim_end(), "@AGENTS.md");
}

#[test]
fn release_fragment_directory_is_gone() {
    assert!(!Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("changes")
        .exists());
}

#[test]
fn proposal_rule_requires_release_section() {
    let config = read("openspec/config.yaml");
    assert!(config.contains("## Release"));
    assert!(config.contains("Intent: none|patch|minor|major"));
    assert!(config.contains("Note:"));
}
