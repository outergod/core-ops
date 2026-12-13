//! Managed Quadlet root ownership: adoption of top-level files, leftovers of
//! earlier releases, and foreign files next to the managed root
//! (quadlet-artifacts/Adoption of top-level files, Leftovers of earlier
//! releases, Quadlet directory ownership; reconciliation/Managed ownership
//! scope).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::integration::env_lock::path_lock;
use crate::integration::source_repo_support::{git_init_commit, HostGuard};
use core_ops::cli::apply::{apply_with_report, ApplyTarget};
use core_ops::io::observed::{read_observed_state_with_ownership, QuadletOwnership};
use core_ops::io::repo::{load_desired_state, HOST_OVERRIDE_ENV};
use core_ops::io::source_ref::detect_provenance;
use core_ops::io::state::STATE_FILE_ENV;
use core_ops::io::systemd::SYSTEMD_UNIT_DIR_ENV;

const ALPHA: &str = "[Container]\nImage=alpine\n";
const OLD: &str = "[Container]\nImage=old\n";

struct EnvGuard(Vec<(&'static str, Option<std::ffi::OsString>)>);

impl EnvGuard {
    fn set(vars: &[(&'static str, &std::ffi::OsStr)]) -> Self {
        let previous = vars
            .iter()
            .map(|(key, value)| {
                let previous = std::env::var_os(key);
                std::env::set_var(key, value);
                (*key, previous)
            })
            .collect();
        Self(previous)
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (key, previous) in &self.0 {
            match previous {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

/// A host with a generator directory, an empty managed root below it, a
/// logging `systemctl` stub that reports every unit active, a private systemd
/// unit directory and a private state file.
struct Host {
    tmp: tempfile::TempDir,
    generator: PathBuf,
    managed: PathBuf,
    log: PathBuf,
    state_file: PathBuf,
    _env: EnvGuard,
    _host: HostGuard,
}

impl Host {
    /// Caller must hold `path_lock()`.
    fn new() -> Self {
        let host_guard = HostGuard::capture();
        let tmp = tempfile::TempDir::new().expect("tempdir");
        let generator = tmp.path().join("containers-systemd");
        let managed = generator.join("core-ops");
        fs::create_dir_all(&managed).expect("managed root");
        let units = tmp.path().join("systemd-system");
        fs::create_dir_all(&units).expect("unit dir");
        let bin = tmp.path().join("bin");
        fs::create_dir_all(&bin).expect("bin dir");
        let log = tmp.path().join("systemctl.log");
        let stub = bin.join("systemctl");
        fs::write(
            &stub,
            format!(
                "#!/bin/sh\necho \"$@\" >> \"{}\"\ncase \"$1\" in\n  show) echo ActiveState=active; echo UnitFileState=enabled ;;\n  is-system-running) echo running ;;\nesac\nexit 0\n",
                log.display()
            ),
        )
        .expect("write systemctl stub");
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        let path = format!(
            "{}:{}",
            bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let state_file = tmp.path().join("state/status.json");
        let env = EnvGuard::set(&[
            ("PATH", path.as_ref()),
            (SYSTEMD_UNIT_DIR_ENV, units.as_os_str()),
            (STATE_FILE_ENV, state_file.as_os_str()),
            (HOST_OVERRIDE_ENV, "example-host".as_ref()),
        ]);
        Self {
            tmp,
            generator,
            managed,
            log,
            state_file,
            _env: env,
            _host: host_guard,
        }
    }

    /// A git repository whose `app` service provides the given Quadlet files.
    fn repo(&self, name: &str, files: &[(&str, &str)]) -> (PathBuf, String) {
        let repo = self.tmp.path().join(name);
        let quadlet = repo.join("services/app/quadlet");
        fs::create_dir_all(&quadlet).expect("quadlet dir");
        for (file, contents) in files {
            fs::write(quadlet.join(file), contents).expect("write quadlet file");
        }
        let hosts = repo.join("hosts/example-host");
        fs::create_dir_all(&hosts).expect("hosts dir");
        fs::write(
            hosts.join("host.yaml"),
            "host: example-host\nservices:\n  - app\n",
        )
        .expect("write host.yaml");
        let rev = git_init_commit(&repo);
        (repo, rev)
    }

    fn apply_initd(&self, repo: &Path, rev: &str) -> core_ops::cli::apply::ApplyReportBundle {
        let target = ApplyTarget::initd(repo.to_str().unwrap(), rev, Some(self.state_file.clone()));
        let bundle = apply_with_report(&target, &self.managed, true, false).expect("apply");
        assert_eq!(
            bundle.result.run.status,
            core_ops::core::types::RunStatus::Success,
            "{}",
            bundle.human_report
        );
        bundle
    }

    /// Moves a managed file to the top level, where releases before the
    /// managed root wrote it.
    fn demote(&self, file: &str) {
        fs::rename(self.managed.join(file), self.generator.join(file)).expect("move to top level");
    }

    fn take_log(&self) -> String {
        let log = fs::read_to_string(&self.log).unwrap_or_default();
        let _ = fs::remove_file(&self.log);
        log
    }
}

fn observe(
    host: &Host,
    repo: &Path,
    rev: &str,
    ownership: QuadletOwnership,
) -> core_ops::core::types::ForeignQuadlets {
    let desired = load_desired_state(repo.to_str().unwrap(), rev).expect("desired state");
    read_observed_state_with_ownership(&host.managed, Some(&desired), None, &ownership)
        .expect("observed state")
        .foreign
}

fn baseline(names: &[&str]) -> Option<BTreeSet<String>> {
    Some(names.iter().map(|name| name.to_string()).collect())
}

// ---- Adoptability ----

#[test]
fn top_level_file_is_adoptable_through_the_baseline() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = Host::new();
    let (repo, rev) = host.repo("repo", &[("alpha.container", ALPHA)]);
    fs::write(host.generator.join("alpha.container"), ALPHA).expect("top-level file");

    let foreign = observe(
        &host,
        &repo,
        &rev,
        QuadletOwnership {
            baseline: baseline(&["alpha.container"]),
            adopt: false,
        },
    );

    assert!(
        foreign.adopted.contains_key("alpha.container"),
        "{foreign:?}"
    );
    assert!(foreign.blocked.is_empty(), "{foreign:?}");
}

#[test]
fn top_level_file_is_adoptable_through_the_flag() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = Host::new();
    let (repo, rev) = host.repo("repo", &[("alpha.container", ALPHA)]);
    fs::write(host.generator.join("alpha.container"), ALPHA).expect("top-level file");

    let without = observe(
        &host,
        &repo,
        &rev,
        QuadletOwnership {
            baseline: baseline(&[]),
            adopt: false,
        },
    );
    let with = observe(
        &host,
        &repo,
        &rev,
        QuadletOwnership {
            baseline: baseline(&[]),
            adopt: true,
        },
    );

    assert!(
        without.blocked["alpha.container"].ends_with("; rerun with --adopt"),
        "{without:?}"
    );
    assert!(with.adopted.contains_key("alpha.container"), "{with:?}");
}

#[test]
fn file_outside_the_top_level_is_never_adoptable() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = Host::new();
    let (repo, rev) = host.repo("repo", &[("alpha.container", ALPHA)]);
    let other = host.generator.join("other-tool");
    fs::create_dir_all(&other).expect("other tool dir");
    fs::write(other.join("alpha.container"), ALPHA).expect("foreign file");

    let foreign = observe(
        &host,
        &repo,
        &rev,
        QuadletOwnership {
            baseline: baseline(&["alpha.container"]),
            adopt: true,
        },
    );

    assert_eq!(
        foreign.blocked["alpha.container"],
        format!("shadowed by {}", other.join("alpha.container").display())
    );
    assert!(foreign.adopted.is_empty(), "{foreign:?}");
}

// ---- quadlet-artifacts/Adoption of top-level files ----

#[test]
fn apply_adopts_file_written_by_an_earlier_release_without_restart() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = Host::new();
    let (repo, rev) = host.repo("repo", &[("alpha.container", ALPHA)]);
    host.apply_initd(&repo, &rev);
    host.demote("alpha.container");
    host.take_log();

    host.apply_initd(&repo, &rev);

    let log = host.take_log();
    assert_eq!(
        fs::read_to_string(host.managed.join("alpha.container")).expect("managed file"),
        ALPHA
    );
    assert!(!host.generator.join("alpha.container").exists());
    assert!(log.contains("daemon-reload"), "{log}");
    assert!(!log.contains("restart alpha.service"), "{log}");
}

#[test]
fn apply_adopt_takes_over_a_foreign_file_and_restarts() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = Host::new();
    let (repo, _) = host.repo("repo", &[("alpha.container", ALPHA)]);
    fs::write(
        host.generator.join("alpha.container"),
        "[Container]\nImage=other\n",
    )
    .expect("foreign file");
    let source = detect_provenance(&repo).expect("stateless source");
    let target = ApplyTarget::stateless(source).with_adopt(true);

    apply_with_report(&target, &host.managed, true, false).expect("apply --adopt");

    let log = host.take_log();
    assert_eq!(
        fs::read_to_string(host.managed.join("alpha.container")).expect("managed file"),
        ALPHA
    );
    assert!(!host.generator.join("alpha.container").exists());
    assert!(log.contains("daemon-reload"), "{log}");
    assert!(log.contains("restart alpha.service"), "{log}");
}

// ---- quadlet-artifacts/Leftovers of earlier releases ----

#[test]
fn apply_removes_leftover_recorded_in_the_baseline() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = Host::new();
    let (v1, v1_rev) = host.repo("v1", &[("alpha.container", ALPHA), ("old.container", OLD)]);
    let (v2, v2_rev) = host.repo("v2", &[("alpha.container", ALPHA)]);
    host.apply_initd(&v1, &v1_rev);
    host.demote("old.container");
    host.take_log();

    let bundle = host.apply_initd(&v2, &v2_rev);

    let log = host.take_log();
    assert!(!host.generator.join("old.container").exists());
    assert!(log.contains("stop old.service"), "{log}");
    assert!(log.contains("daemon-reload"), "{log}");
    assert!(
        bundle
            .machine_report
            .contains("left by an earlier core-ops release"),
        "{}",
        bundle.machine_report
    );
}

#[test]
fn apply_removes_both_copies_left_by_an_interrupted_adoption() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = Host::new();
    let (v1, v1_rev) = host.repo("v1", &[("alpha.container", ALPHA), ("old.container", OLD)]);
    let (v2, v2_rev) = host.repo("v2", &[("alpha.container", ALPHA)]);
    host.apply_initd(&v1, &v1_rev);
    // An adoption that wrote the managed copy but stopped before removing
    // the top-level file.
    fs::copy(
        host.managed.join("old.container"),
        host.generator.join("old.container"),
    )
    .expect("top-level copy");
    host.take_log();

    host.apply_initd(&v2, &v2_rev);

    let log = host.take_log();
    assert!(!host.managed.join("old.container").exists());
    assert!(!host.generator.join("old.container").exists());
    assert!(log.contains("stop old.service"), "{log}");
}

#[test]
fn foreign_container_next_to_the_managed_root_is_untouched() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = Host::new();
    let (repo, rev) = host.repo("repo", &[("alpha.container", ALPHA)]);
    host.apply_initd(&repo, &rev);
    let guest = host.generator.join("guest.container");
    fs::write(&guest, "[Container]\nImage=guest\n").expect("foreign file");
    host.take_log();

    let bundle = host.apply_initd(&repo, &rev);

    let log = host.take_log();
    assert!(guest.exists());
    assert!(!log.contains("guest"), "{log}");
    assert!(
        !bundle.machine_report.contains("guest"),
        "{}",
        bundle.machine_report
    );
}

#[test]
fn apply_adopt_works_with_a_relative_quadlet_dir() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let host = Host::new();
    let (repo, _) = host.repo("repo", &[("alpha.container", ALPHA)]);
    fs::write(host.generator.join("alpha.container"), ALPHA).expect("top-level file");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_core-ops"))
        .current_dir(host.tmp.path())
        .args([
            "apply",
            "--host",
            "example-host",
            "--adopt",
            "--source-repo",
        ])
        .arg(&repo)
        .args(["--quadlet-dir", "containers-systemd/core-ops"])
        .output()
        .expect("run core-ops apply");

    assert!(output.status.success(), "apply failed: {output:?}");
    assert!(host.managed.join("alpha.container").is_file());
    assert!(!host.generator.join("alpha.container").exists());
}
