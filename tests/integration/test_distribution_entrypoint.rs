use std::fs;
use std::path::Path;

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

#[test]
fn readme_contains_required_entrypoint_sections() {
    let contents = fs::read_to_string(repo_root().join("README.md")).expect("read README");

    let mut last = 0;
    for heading in [
        "# CoreOps\n",
        "\n## How it works\n",
        "\n## Why CoreOps exists\n",
        "\n## What CoreOps Is Not\n",
        "\n## Real-world examples\n",
        "\n## Quick start\n",
        "\n### Supported systems\n",
        "\n## Trust and release model\n",
        "\n## AI Authorship\n",
        "\n## Target audience\n",
        "\n## License\n",
        "\n## Further reading\n",
    ] {
        let at = contents
            .find(heading)
            .unwrap_or_else(|| panic!("missing heading: {}", heading.trim()));
        assert!(at >= last, "heading out of order: {}", heading.trim());
        last = at;
    }
}

#[test]
fn readme_states_supported_and_unsupported_system_classes() {
    let contents = fs::read_to_string(repo_root().join("README.md")).expect("read README");

    assert!(contents.contains("**Supported:** Fedora CoreOS"));
    assert!(contents.contains("other systemd-based hosts (untested)"));
    assert!(contents.contains("**Unsupported:** non-systemd environments"));
    assert!(contents.contains("running CoreOps from"));
    assert!(contents.contains("a container is not a supported consumption method"));
}

#[test]
fn readme_embeds_recorded_demo() {
    let root = repo_root();
    let contents = fs::read_to_string(root.join("README.md")).expect("read README");

    let demo = contents.find("docs/assets/core-ops-demo.gif").expect("demo GIF embedded");
    assert!(demo < contents.find("## How it works").expect("How it works heading"));
    for path in [
        "docs/assets/core-ops-demo.gif",
        "docs/assets/core-ops-demo.cast",
        "docs/record-demo.sh",
    ] {
        assert!(contents.contains(path), "README should reference {path}");
        assert!(root.join(path).exists(), "missing {path}");
    }
}

#[test]
fn readme_describes_current_release_process() {
    let contents = fs::read_to_string(repo_root().join("README.md")).expect("read README");

    assert!(contents.contains("core-ops-release prepare"));
    assert!(contents.contains("core-ops-release validate"));
    assert!(!contents.contains("changes/"), "retired change fragments");
    assert!(!contents.contains("core-ops-release promote"), "retired promote step");
}
