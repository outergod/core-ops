use std::fs;
use std::path::{Path, PathBuf};

use crate::integration::env_lock::path_lock;
use crate::integration::source_repo_support::{git_init_commit, HostGuard};
use core_ops::io::repo::HOST_OVERRIDE_ENV;
use core_ops::core::errors::CoreError;
use core_ops::core::reconcile::{reconcile_apply, reconcile_plan, ReconcileDependencies};
use core_ops::io::apply::apply_plan;
use core_ops::io::observed::read_observed_state;
use core_ops::io::repo::load_desired_state;
use core_ops::io::systemd::SYSTEMD_UNIT_DIR_ENV;

fn temp_dir(prefix: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    path.push(format!("{}_{}", prefix, nanos));
    path
}

fn init_git_repo(repo: &Path) -> String {
    fs::create_dir_all(repo).expect("create repo");
    let svc_quadlet = repo.join("services/triad/quadlet");
    let svc_systemd = repo.join("services/triad/systemd");
    let hosts = repo.join("hosts/example-host");
    fs::create_dir_all(&svc_quadlet).expect("quadlet dir");
    fs::create_dir_all(&svc_systemd).expect("systemd dir");
    fs::create_dir_all(&hosts).expect("hosts dir");
    fs::write(
        svc_quadlet.join("alpha.container"),
        "[Container]\nImage=alpine\n",
    )
    .expect("write container");
    fs::write(
        svc_systemd.join("beta.socket"),
        "[Socket]\nListenStream=8080\n",
    )
    .expect("write socket");
    fs::write(
        svc_quadlet.join("gamma.volume"),
        "[Volume]\nDriver=local\n",
    )
    .expect("write volume");
    fs::write(
        hosts.join("host.yaml"),
        "host: example-host\nservices:\n  - triad\n",
    )
    .expect("write host.yaml");
    git_init_commit(repo)
}

fn write_systemctl_stub(dir: &Path) {
    let bin_path = dir.join("systemctl");
    let script = r#"#!/bin/sh
case "$1" in
  is-system-running)
    echo "running"
    exit 0
    ;;
  show)
    echo "ActiveState=active"
    echo "UnitFileState=enabled"
    exit 0
    ;;
  *)
    exit 0
    ;;
esac
"#;
    fs::write(&bin_path, script).expect("write systemctl stub");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&bin_path).expect("metadata").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&bin_path, perms).expect("chmod");
    }
}

#[test]
fn reconcile_apply_supports_socket_and_volume_quadlets() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = temp_dir("core_ops_repo_artifacts");
    let rev = init_git_repo(&repo);

    let temp = temp_dir("core_ops_artifacts");
    fs::create_dir_all(&temp).expect("temp dir");
    write_systemctl_stub(&temp);

    let old_path = std::env::var("PATH").unwrap_or_default();
    let new_path = format!("{}:{}", temp.display(), old_path);
    std::env::set_var("PATH", new_path);
    let _guard = PathGuard { previous: old_path };

    let host_quadlets = temp.join("host_quadlets").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("host quadlets");
    let systemd_units = temp.join("systemd_units");
    fs::create_dir_all(&systemd_units).expect("systemd units");
    let _systemd_guard = EnvGuard::set(SYSTEMD_UNIT_DIR_ENV, &systemd_units);

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, true)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    let result = reconcile_apply(&deps).expect("apply");
    assert_eq!(result.run.summary, "converged");

    assert!(host_quadlets.join("alpha.container").exists());
    assert!(systemd_units.join("beta.socket").exists());
    assert!(host_quadlets.join("gamma.volume").exists());
}

#[test]
fn stray_socket_in_quadlet_dir_is_neither_planned_nor_removed() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");

    let repo = temp_dir("core_ops_repo_stray_socket");
    let svc_systemd = repo.join("services/web/systemd");
    let hosts = repo.join("hosts/example-host");
    fs::create_dir_all(&svc_systemd).expect("systemd dir");
    fs::create_dir_all(&hosts).expect("hosts dir");
    fs::write(
        svc_systemd.join("http.socket"),
        "[Socket]\nListenStream=80\n",
    )
    .expect("write socket");
    fs::write(
        hosts.join("host.yaml"),
        "host: example-host\nservices:\n  - web\n",
    )
    .expect("write host.yaml");
    let rev = git_init_commit(&repo);

    let temp = temp_dir("core_ops_stray_socket");
    fs::create_dir_all(&temp).expect("temp dir");
    write_systemctl_stub(&temp);
    let old_path = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", temp.display(), old_path));
    let _guard = PathGuard { previous: old_path };

    let host_quadlets = temp.join("host_quadlets").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("host quadlets");
    let systemd_units = temp.join("systemd_units");
    fs::create_dir_all(&systemd_units).expect("systemd units");
    let _systemd_guard = EnvGuard::set(SYSTEMD_UNIT_DIR_ENV, &systemd_units);

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, true)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    // Converge first, so the marked socket in the unit directory matches
    // desired state; then drop a foreign copy into the Quadlet directory.
    reconcile_apply(&deps).expect("initial apply");
    assert!(systemd_units.join("http.socket").exists());
    let stray = host_quadlets.join("http.socket");
    let stray_contents = "[Socket]\nListenStream=8080\n";
    fs::write(&stray, stray_contents).expect("write stray socket");

    let desired = load_desired_state(repo.to_str().unwrap(), &rev).expect("desired");
    let observed =
        read_observed_state(&host_quadlets, Some(&desired), None).expect("observed state");
    let sockets: Vec<_> = observed
        .workloads
        .iter()
        .filter(|workload| workload.systemd_unit_name == "http.socket")
        .collect();
    assert_eq!(
        sockets.len(),
        1,
        "only the unit-directory socket is observed"
    );

    let planned = reconcile_plan(&deps).expect("plan");
    assert!(
        !planned
            .plan
            .actions
            .iter()
            .any(|action| action.target.contains("http.socket")),
        "unexpected http.socket action: {:?}",
        planned.plan.actions
    );

    reconcile_apply(&deps).expect("second apply");
    assert_eq!(
        fs::read_to_string(&stray).expect("stray socket still present"),
        stray_contents
    );
}

#[test]
fn native_service_replacing_leftover_container_still_plans() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");

    let repo = temp_dir("core_ops_repo_native_replaces_container");
    let svc_systemd = repo.join("services/app/systemd");
    let hosts = repo.join("hosts/example-host");
    fs::create_dir_all(&svc_systemd).expect("systemd dir");
    fs::create_dir_all(&hosts).expect("hosts dir");
    fs::write(
        svc_systemd.join("app.service"),
        "[Service]\nExecStart=/bin/true\n",
    )
    .expect("write service");
    fs::write(
        hosts.join("host.yaml"),
        "host: example-host\nservices:\n  - app\n",
    )
    .expect("write host.yaml");
    let rev = git_init_commit(&repo);

    let temp = temp_dir("core_ops_native_replaces_container");
    fs::create_dir_all(&temp).expect("temp dir");
    write_systemctl_stub(&temp);
    let old_path = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", temp.display(), old_path));
    let _guard = PathGuard { previous: old_path };

    let host_quadlets = temp.join("host_quadlets").join("core-ops");
    fs::create_dir_all(&host_quadlets).expect("host quadlets");
    fs::write(
        host_quadlets.join("app.container"),
        "[Container]\nImage=alpine\n",
    )
    .expect("write leftover container");
    let systemd_units = temp.join("systemd_units");
    fs::create_dir_all(&systemd_units).expect("systemd units");
    // Both files exist, as after an interrupted migration: the native
    // service is written but the old container file is not yet removed.
    fs::write(
        systemd_units.join("app.service"),
        "[Service]\nExecStart=/bin/true\n",
    )
    .expect("write native service");
    let _systemd_guard = EnvGuard::set(SYSTEMD_UNIT_DIR_ENV, &systemd_units);

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, true)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    let planned = reconcile_plan(&deps).expect("plan");
    assert!(
        planned
            .plan
            .actions
            .iter()
            .any(|action| action.target == "app.container"),
        "leftover container is planned for removal: {:?}",
        planned.plan.actions
    );
}

#[test]
fn apply_creates_managed_root_on_first_write() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let _host_guard = HostGuard::capture();
    std::env::set_var(HOST_OVERRIDE_ENV, "example-host");
    let repo = temp_dir("core_ops_repo_managed_root_created");
    let rev = init_git_repo(&repo);

    let temp = temp_dir("core_ops_managed_root_created");
    fs::create_dir_all(&temp).expect("temp dir");
    write_systemctl_stub(&temp);
    let old_path = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", temp.display(), old_path));
    let _guard = PathGuard { previous: old_path };

    let generator = temp.join("containers_systemd");
    fs::create_dir_all(&generator).expect("generator dir");
    let host_quadlets = generator.join("core-ops");
    let systemd_units = temp.join("systemd_units");
    fs::create_dir_all(&systemd_units).expect("systemd units");
    let _systemd_guard = EnvGuard::set(SYSTEMD_UNIT_DIR_ENV, &systemd_units);

    let deps = ReconcileDependencies {
        restart_template_instances: false,
        load_desired: &|| load_desired_state(repo.to_str().unwrap(), &rev).map_err(map_io_error),
        read_observed: &|desired| {
            read_observed_state(&host_quadlets, Some(desired), Some("obs".to_string()))
                .map_err(map_io_error)
        },
        apply_plan: &|plan, desired| {
            apply_plan(plan, &desired.workloads, &host_quadlets, true)
                .map(|_| ())
                .map_err(map_io_error)
        },
    };

    reconcile_apply(&deps).expect("apply");
    assert!(host_quadlets.join("alpha.container").is_file());
}

fn map_io_error<E: std::fmt::Display>(err: E) -> CoreError {
    CoreError::new(core_ops::core::types::FailureClass::Apply, err.to_string())
}

struct PathGuard {
    previous: String,
}

impl Drop for PathGuard {
    fn drop(&mut self) {
        std::env::set_var("PATH", &self.previous);
    }
}

struct EnvGuard {
    key: String,
    previous: Option<std::ffi::OsString>,
}

impl EnvGuard {
    fn set(key: &str, value: &PathBuf) -> Self {
        let previous = std::env::var_os(key);
        std::env::set_var(key, value);
        Self {
            key: key.to_string(),
            previous,
        }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match &self.previous {
            Some(value) => std::env::set_var(&self.key, value),
            None => std::env::remove_var(&self.key),
        }
    }
}

// ---- Template stems by unit kind (source-layout) ----

fn template_repo(files: &[(&str, &str)]) -> (tempfile::TempDir, String) {
    use crate::integration::source_repo_support::{materialize_skeleton, write_host_yaml};
    let (tmp, services, hosts) = materialize_skeleton();
    for (rel, contents) in files {
        let path = services.join("build").join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(&path, contents).expect("write");
    }
    write_host_yaml(&hosts, "example-host", &["build"]);
    let rev = git_init_commit(tmp.path());
    (tmp, rev)
}

fn load_template_repo(
    files: &[(&str, &str)],
) -> Result<core_ops::core::types::DesiredState, core_ops::io::repo::RepoError> {
    use crate::integration::source_repo_support::load_with_host;
    let (tmp, rev) = template_repo(files);
    load_with_host(tmp.path(), &rev, "example-host")
}

#[test]
fn template_container_loads_with_merged_dropin() {
    let state = load_template_repo(&[
        ("quadlet/site-build@.container", "[Container]\nImage=alpine\n"),
        (
            "quadlet/site-build@.container.d/10-env.conf",
            "[Container]\nEnvironment=STAGE=ci\n",
        ),
    ])
    .expect("template container loads");
    let workload = state
        .workloads
        .iter()
        .find(|w| w.systemd_unit_name == "site-build@.container")
        .expect("template workload present");
    assert!(
        workload.quadlet_contents.contains("Environment=STAGE=ci"),
        "drop-in merged: {}",
        workload.quadlet_contents
    );
}

#[test]
fn template_timer_volume_and_container_instance_file_load() {
    let state = load_template_repo(&[
        ("systemd/backup@.timer", "[Timer]\nOnCalendar=daily\n"),
        ("quadlet/cache@.volume", "[Volume]\n"),
        ("quadlet/site-build@main.container", "[Container]\nImage=alpine\n"),
    ])
    .expect("templates load");
    let names: Vec<&str> = state
        .workloads
        .iter()
        .map(|w| w.systemd_unit_name.as_str())
        .collect();
    for expected in ["backup@.timer", "cache@.volume", "site-build@main.container"] {
        assert!(names.contains(&expected), "{expected} missing from {names:?}");
    }
}

#[test]
fn template_native_service_loads() {
    let state = load_template_repo(&[(
        "systemd/backup@.service",
        "[Service]\nType=oneshot\nExecStart=/usr/bin/true %i\n",
    )])
    .expect("template native service loads");
    let workload = state
        .workloads
        .iter()
        .find(|w| w.systemd_unit_name == "backup@.service")
        .expect("backup@.service in desired state");
    assert_eq!(workload.quadlet_type, core_ops::core::types::QuadletType::Service);
}

#[test]
fn template_pod_is_rejected() {
    let err = load_template_repo(&[("quadlet/grp@.pod", "[Pod]\n")])
        .expect_err("template pod rejected");
    let message = err.to_string();
    assert!(
        message.starts_with("template unit not supported: ")
            && message.ends_with("/quadlet/grp@.pod"),
        "unexpected error: {message}"
    );
}

#[test]
fn template_mount_is_rejected() {
    let err = load_template_repo(&[("systemd/data@.mount", "[Mount]\nWhat=x\nWhere=/x\n")])
        .expect_err("template mount rejected");
    assert!(
        err.to_string().starts_with("template unit not supported: "),
        "unexpected error: {err}"
    );
}

#[test]
fn volume_instance_file_is_rejected() {
    let err = load_template_repo(&[("quadlet/cache@main.volume", "[Volume]\n")])
        .expect_err("volume instance file rejected");
    let message = err.to_string();
    assert!(
        message.starts_with("template instance file not supported: ")
            && message.ends_with("/quadlet/cache@main.volume"),
        "unexpected error: {message}"
    );
}

#[test]
fn host_overlay_dropin_for_template_pod_is_rejected() {
    use crate::integration::source_repo_support::{
        load_with_host, materialize_skeleton, write_host_yaml,
    };
    let (tmp, services, hosts) = materialize_skeleton();
    fs::create_dir_all(services.join("build/quadlet")).expect("mkdir");
    fs::write(
        services.join("build/quadlet/site.container"),
        "[Container]\nImage=alpine\n",
    )
    .expect("write");
    write_host_yaml(&hosts, "example-host", &["build"]);
    let overlay = hosts.join("example-host/build/quadlet/grp@.pod.d");
    fs::create_dir_all(&overlay).expect("mkdir overlay");
    fs::write(overlay.join("10.conf"), "[Pod]\n").expect("write");
    let rev = git_init_commit(tmp.path());
    let err = load_with_host(tmp.path(), &rev, "example-host").expect_err("rejected");
    assert!(
        err.to_string().starts_with("template unit not supported: "),
        "unexpected error: {err}"
    );
}
