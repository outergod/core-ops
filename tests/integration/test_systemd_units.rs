use std::path::Path;

#[test]
fn systemd_unit_templates_exist() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let service = root.join("systemd/core-ops.service");
    let timer = root.join("systemd/core-ops.timer");

    assert!(
        service.exists(),
        "missing service template: {}",
        service.display()
    );
    assert!(
        timer.exists(),
        "missing timer template: {}",
        timer.display()
    );
}

#[test]
fn systemd_service_does_not_reference_removed_flags() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let contents = std::fs::read_to_string(root.join("systemd/core-ops.service"))
        .expect("read core-ops.service");

    assert!(
        !contents.contains("--repo"),
        "core-ops.service must not reference removed --repo flag"
    );
    assert!(
        !contents.contains("--rev"),
        "core-ops.service must not reference removed --rev flag"
    );
    assert!(
        contents
            .lines()
            .any(|line| line == "ExecStart=/usr/local/bin/core-ops agent"),
        "core-ops.service ExecStart must be '/usr/local/bin/core-ops agent'"
    );
}

#[test]
fn systemd_service_exec_start_matches_readme_install_path() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let readme = std::fs::read_to_string(root.join("README.md")).expect("read README.md");
    let service = std::fs::read_to_string(root.join("systemd/core-ops.service"))
        .expect("read core-ops.service");

    let install_path = readme
        .lines()
        .find_map(|line| line.strip_prefix("install -m 0755 core-ops-linux-<arch> "))
        .expect("README must document 'install -m 0755 core-ops-linux-<arch> <path>'")
        .trim();
    let exec_start = service
        .lines()
        .find_map(|line| line.strip_prefix("ExecStart="))
        .expect("core-ops.service must have an ExecStart= line");

    assert!(
        exec_start.starts_with(&format!("{install_path} ")),
        "core-ops.service ExecStart '{exec_start}' must run the README install path '{install_path}'"
    );
}
