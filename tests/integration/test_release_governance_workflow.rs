use std::fs;
use std::path::Path;

fn ci_workflow() -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows/ci.yml"))
        .expect("read ci workflow")
}

#[test]
fn ci_job_validates_pull_requests_and_master_pushes() {
    let contents = ci_workflow();
    for snippet in [
        "Release Governance",
        "fetch-depth: 2",
        "if: github.event_name == 'pull_request'",
        "cargo run --bin core-ops-release -- validate --base-ref HEAD^",
        "if: github.event_name == 'push'",
        "git fetch --no-tags --depth=1 origin \"${{ github.event.before }}\"",
        "cargo run --bin core-ops-release -- validate --base-ref \"${{ github.event.before }}\"",
    ] {
        assert!(
            contents.contains(snippet),
            "missing workflow snippet: {snippet}"
        );
    }
}

#[test]
fn release_job_publishes_from_committed_changelog_without_pushing() {
    let contents = ci_workflow();
    let release_job = &contents[contents.find("\n  release:").expect("release job")..];
    for snippet in [
        "gh release view \"${tag}\" --json isDraft",
        "a DRAFT release for ${tag} exists",
        "awk \"/^## \\[${version}\\]/",
        "--notes-file \"${{ steps.notes.outputs.notes_file }}\"",
        "gh release create \"${tag}\"",
    ] {
        assert!(
            release_job.contains(snippet),
            "missing release job snippet: {snippet}"
        );
    }
    for forbidden in [
        "create-github-app-token",
        "APP_ID",
        "APP_PRIVATE_KEY",
        "promote",
        "git push",
        "git commit",
    ] {
        assert!(
            !contents.contains(forbidden),
            "workflow must not contain: {forbidden}"
        );
    }
}
