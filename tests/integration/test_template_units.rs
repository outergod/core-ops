//! Template units (unit-activation): observation never queries a template
//! and lists running instances by pattern.

use std::fs;
use std::path::{Path, PathBuf};

use crate::integration::env_lock::path_lock;
use core_ops::core::types::{
    Boundaries, BoundaryScope, DesiredState, EnabledState, Invariant, QuadletType, RestartPolicy,
    Workload,
};
use core_ops::io::observed::read_observed_state;
use core_ops::io::systemd::SYSTEMD_UNIT_DIR_ENV;

/// A `systemctl` stub that behaves like systemd for templates: `show` of a
/// template unit fails, and `list-units` reports `site-build@main.service` as
/// activating. `show --property=Id,FragmentPath` reports a unit's own fragment
/// when `<dir>/own-<unit>` exists and the template's otherwise. Every
/// invocation is appended to `<dir>/systemctl.log`.
pub fn write_template_systemctl_stub(dir: &Path) {
    let log = dir.join("systemctl.log");
    let script = format!(
        r#"#!/bin/sh
echo "$@" >> "{log}"
case "$1" in
  is-system-running)
    echo "running"
    ;;
  show)
    if [ "$2" = "--property=Id,FragmentPath" ]; then
      shift 3
      for unit in "$@"; do
        echo "Id=$unit"
        if [ -e "{dir}/own-$unit" ]; then
          echo "FragmentPath=/etc/systemd/system/$unit"
        else
          echo "FragmentPath=/run/systemd/generator/$(echo "$unit" | sed 's/@[^.]*\./@./')"
        fi
        echo
      done
      exit 0
    fi
    case "$2" in
      *@.service|*@.timer|*@.socket)
        echo "Failed to get properties: Unit name $2 is neither a valid invocation ID nor unit name." >&2
        exit 1
        ;;
    esac
    echo "ActiveState=active"
    echo "UnitFileState=enabled"
    ;;
  list-units)
    for arg in "$@"; do pattern="$arg"; done
    case "$pattern" in
      site-build@\*.service)
        echo "site-build@main.service loaded activating start start site-build@main"
        ;;
    esac
    ;;
esac
exit 0
"#,
        log = log.display(),
        dir = dir.display()
    );
    let bin_path = dir.join("systemctl");
    fs::write(&bin_path, script).expect("write systemctl stub");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&bin_path).expect("metadata").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&bin_path, perms).expect("chmod");
    }
}

pub struct StubEnv {
    pub dir: tempfile::TempDir,
    previous_path: String,
    previous_unit_dir: Option<std::ffi::OsString>,
}

impl StubEnv {
    /// Caller must hold `path_lock()`.
    pub fn new() -> Self {
        let dir = tempfile::TempDir::new().expect("tempdir");
        write_template_systemctl_stub(dir.path());
        fs::create_dir_all(dir.path().join("quadlets")).expect("quadlets");
        fs::create_dir_all(dir.path().join("units")).expect("units");
        let previous_path = std::env::var("PATH").unwrap_or_default();
        std::env::set_var("PATH", format!("{}:{previous_path}", dir.path().display()));
        let previous_unit_dir = std::env::var_os(SYSTEMD_UNIT_DIR_ENV);
        std::env::set_var(SYSTEMD_UNIT_DIR_ENV, dir.path().join("units"));
        Self {
            dir,
            previous_path,
            previous_unit_dir,
        }
    }

    pub fn quadlet_dir(&self) -> PathBuf {
        self.dir.path().join("quadlets")
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.dir.path().join("systemctl.log")).unwrap_or_default()
    }
}

impl Drop for StubEnv {
    fn drop(&mut self) {
        std::env::set_var("PATH", &self.previous_path);
        match &self.previous_unit_dir {
            Some(value) => std::env::set_var(SYSTEMD_UNIT_DIR_ENV, value),
            None => std::env::remove_var(SYSTEMD_UNIT_DIR_ENV),
        }
    }
}

fn workload(file_name: &str, quadlet_type: QuadletType, contents: &str) -> Workload {
    Workload {
        name: file_name
            .rsplit_once('.')
            .map_or(file_name, |(stem, _)| stem)
            .to_string(),
        quadlet_type,
        quadlet_contents: contents.to_string(),
        systemd_unit_name: file_name.to_string(),
        enabled_state: EnabledState::Enabled,
        restart_policy: RestartPolicy::Always,
    }
}

fn desired(workloads: Vec<Workload>) -> DesiredState {
    DesiredState {
        repository_ref: "repo".to_string(),
        revision_id: "rev".to_string(),
        requested_repository: None,
        requested_ref: None,
        workloads,
        mount_declarations: Vec::new(),
        mount_dependencies: Vec::new(),
        managed_config_paths: Vec::new(),
        managed_config_roots: Vec::new(),
        invariants: vec![Invariant::BoundariesDeclared, Invariant::DeterministicPlan],
        boundaries: Boundaries {
            scopes: vec![BoundaryScope::QuadletSystemd],
        },
    }
}

#[test]
fn observation_skips_template_units_and_lists_instances() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let env = StubEnv::new();
    let contents = "[Container]\nImage=alpine\n";
    fs::write(env.quadlet_dir().join("site-build@.container"), contents).expect("template");
    fs::write(env.quadlet_dir().join("alpha.container"), contents).expect("alpha");

    let with_template = desired(vec![
        workload("site-build@.container", QuadletType::Container, contents),
        workload("alpha.container", QuadletType::Container, contents),
    ]);
    let without_template = desired(vec![workload(
        "alpha.container",
        QuadletType::Container,
        contents,
    )]);

    for desired in [Some(&with_template), Some(&without_template), None] {
        let observed = read_observed_state(&env.quadlet_dir(), desired, None)
            .expect("template on disk never fails observation");
        let units: Vec<&str> = observed.units.iter().map(|u| u.unit_name.as_str()).collect();
        assert!(units.contains(&"alpha.service"), "{units:?}");
        assert!(!units.iter().any(|u| u.contains('@')), "{units:?}");
        assert_eq!(
            observed.template_instances.get("site-build@.container"),
            Some(&vec!["site-build@main.service".to_string()])
        );
    }
    let log = env.log();
    assert!(!log.contains("show site-build@.service"), "{log}");
    assert!(log.contains("list-units"), "{log}");
}

#[test]
fn volume_templates_are_never_listed() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let env = StubEnv::new();
    fs::write(env.quadlet_dir().join("cache@.volume"), "[Volume]\n").expect("volume");
    let observed = read_observed_state(&env.quadlet_dir(), None, None).expect("observe");
    assert!(observed.template_instances.is_empty());
    assert!(observed.units.is_empty());
    let log = env.log();
    assert!(!log.contains("list-units"), "{log}");
    assert!(!log.contains("cache-volume@"), "{log}");
}

#[test]
fn unit_with_its_own_file_is_not_a_template_instance() {
    let _lock = path_lock().lock().unwrap_or_else(|err| err.into_inner());
    let env = StubEnv::new();
    let contents = "[Container]\nImage=alpine\n";
    fs::write(env.quadlet_dir().join("site-build@.container"), contents).expect("template");
    // systemd loads `site-build@main.service` from its own unit file, which
    // core-ops neither manages nor observes.
    fs::write(env.dir.path().join("own-site-build@main.service"), "").expect("marker");

    let observed = read_observed_state(&env.quadlet_dir(), None, None).expect("observe");

    assert!(
        !observed.template_instances.contains_key("site-build@.container"),
        "{:?}",
        observed.template_instances
    );
    let log = env.log();
    assert!(
        log.contains("show --property=Id,FragmentPath -- site-build@main.service"),
        "{log}"
    );
}
