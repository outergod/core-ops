use std::collections::BTreeSet;
use std::path::Path;

use crate::core::types::{MountDeclaration, QuadletType, ServiceDependencyEdit};

/// A unit file is a template when its name without the final extension ends
/// in `@` (`site-build@.container`, `backup@.timer`, `site-build@.service`).
/// Config payloads (`/…`) and socket drop-ins (`….socket.d/…`) never are.
pub fn is_template_unit_file(name: &str) -> bool {
    if name.contains('/') {
        return false;
    }
    name.rsplit_once('.')
        .is_some_and(|(stem, _)| stem.ends_with('@'))
}

/// unit-activation/Installable native units: a non-template native unit
/// (`.socket`, `.timer`, `.path`, `.target`, `.mount`, `.automount`) whose
/// `[Install]` section assigns a non-empty `WantedBy=`, `RequiredBy=`,
/// `UpheldBy=` or `Alias=`. These are list directives, so an empty assignment
/// resets what earlier ones added. Whitespace around `=` is allowed and
/// comment lines are skipped. `Also=` alone does not count.
pub fn is_installable_unit(name: &str, quadlet_type: &QuadletType, contents: &str) -> bool {
    if !is_native_unit_type(quadlet_type) || is_template_unit_file(name) {
        return false;
    }
    const KEYS: [&str; 4] = ["WantedBy", "RequiredBy", "UpheldBy", "Alias"];
    let mut assigned = [false; KEYS.len()];
    let mut in_install = false;
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(header) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            in_install = header.trim() == "Install";
            continue;
        }
        if !in_install {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if let Some(index) = KEYS.iter().position(|known| *known == key.trim_end()) {
            assigned[index] = !value.trim().is_empty();
        }
    }
    assigned.contains(&true)
}

/// Native systemd unit kinds core-ops writes verbatim, as opposed to Quadlets,
/// socket drop-ins and config payloads.
pub fn is_native_unit_type(quadlet_type: &QuadletType) -> bool {
    matches!(
        quadlet_type,
        QuadletType::Service
            | QuadletType::Socket
            | QuadletType::Timer
            | QuadletType::Path
            | QuadletType::Target
            | QuadletType::Mount
            | QuadletType::Automount
    )
}

/// Units activated as a service of their own: containers and native services,
/// which share the socket pairing and on-demand rules.
pub fn is_service_like(quadlet_type: &QuadletType) -> bool {
    matches!(quadlet_type, QuadletType::Container | QuadletType::Service)
}

/// The `systemctl list-units` pattern matching a template's instances, such as
/// `site-build@*.service` for `site-build@.container`. `None` for non-templates.
pub fn template_instance_pattern(name: &str) -> Option<String> {
    let (prefix, suffix) = template_unit_parts(name)?;
    Some(format!("{prefix}*{suffix}"))
}

/// Splits a template's runtime unit into the part up to and including `@` and
/// the suffix after it: `cache@.volume` → (`cache-volume@`, `.service`).
pub fn template_unit_parts(name: &str) -> Option<(String, String)> {
    if !is_template_unit_file(name) {
        return None;
    }
    let unit = systemd_unit_for_quadlet_file(name);
    let at = unit.rfind('@')?;
    Some((unit[..=at].to_string(), unit[at + 1..].to_string()))
}

pub fn systemd_unit_for_quadlet_file(unit_file: &str) -> String {
    if is_template_unit_file(unit_file) {
        // Quadlet and systemd put the kind suffix before the `@`:
        // `cache@.volume` → `cache-volume@.service`.
        let (stem, ext) = unit_file.rsplit_once('.').unwrap_or((unit_file, ""));
        let base = stem.trim_end_matches('@');
        let unit = systemd_unit_for_quadlet_file(&format!("{base}.{ext}"));
        let dot = unit.rfind('.').unwrap_or(unit.len());
        return format!("{}@{}", &unit[..dot], &unit[dot..]);
    }
    let path = Path::new(unit_file);
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or(unit_file);
    let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");

    match ext {
        "service" => unit_file.to_string(),
        "socket" => format!("{stem}.socket"),
        "mount" => format!("{stem}.mount"),
        "automount" => format!("{stem}.automount"),
        // Native systemd unit kinds preserve their extension verbatim
        // — `backup.timer` runs as `backup.timer`, NOT `backup.service`.
        "timer" => format!("{stem}.timer"),
        "target" => format!("{stem}.target"),
        "path" => format!("{stem}.path"),
        "volume" => format!("{stem}-volume.service"),
        "network" => format!("{stem}-network.service"),
        "pod" => format!("{stem}-pod.service"),
        _ => format!("{stem}.service"),
    }
}

pub fn render_mount_unit(declaration: &MountDeclaration) -> (String, String) {
    let mut contents = String::from("[Unit]\n");
    if declaration.network_backed {
        contents.push_str("After=network-online.target\nWants=network-online.target\n");
    }
    contents.push_str("\n[Mount]\n");
    contents.push_str(&format!("What={}\n", declaration.source));
    contents.push_str(&format!("Where={}\n", declaration.target_path));
    contents.push_str(&format!("Type={}\n", declaration.fstype));
    if !declaration.mount_options.is_empty() {
        contents.push_str(&format!(
            "Options={}\n",
            declaration.mount_options.join(",")
        ));
    }
    (declaration.mount_unit_name(), contents)
}

pub fn render_automount_unit(declaration: &MountDeclaration) -> Option<(String, String)> {
    let unit_name = declaration.automount_unit_name()?;
    let contents = format!(
        "[Unit]\nAfter=network-online.target\nWants=network-online.target\n\n[Automount]\nWhere={}\n",
        declaration.target_path
    );
    Some((unit_name, contents))
}

pub fn apply_service_mount_dependencies(
    base_contents: &str,
    edit: &ServiceDependencyEdit,
) -> String {
    let mut result = base_contents.trim_end().to_string();
    if !result.ends_with('\n') {
        result.push('\n');
    }
    result.push_str("\n# mount-dependencies: core-ops\n");

    // systemd honours all three only in [Unit]; under [Service] it ignores
    // RequiresMountsFor= with an "Unknown key" warning.
    let directives: Vec<String> = [
        ("RequiresMountsFor", &edit.requires_mounts_for),
        ("After", &edit.after_units),
        ("Requires", &edit.requires_units),
    ]
    .into_iter()
    .map(|(key, values)| (key, join_values(values)))
    .filter(|(_, value)| !value.is_empty())
    .map(|(key, value)| format!("{key}={value}\n"))
    .collect();
    if !directives.is_empty() {
        result.push_str("[Unit]\n");
        result.push_str(&directives.concat());
    }

    result
}

fn join_values(values: &[String]) -> String {
    let deduped: BTreeSet<&str> = values.iter().map(String::as_str).collect();
    deduped.into_iter().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{
        apply_service_mount_dependencies, is_installable_unit, is_template_unit_file,
        systemd_unit_for_quadlet_file, template_instance_pattern,
    };
    use crate::core::types::{QuadletType, ServiceDependencyEdit};

    fn dependency_edit(mounts_for: &[&str], units: &[&str]) -> ServiceDependencyEdit {
        let owned = |values: &[&str]| values.iter().map(|value| value.to_string()).collect();
        ServiceDependencyEdit {
            service_name: "immich".to_string(),
            requires_mounts_for: owned(mounts_for),
            after_units: owned(units),
            requires_units: owned(units),
        }
    }

    #[test]
    fn mount_dependencies_render_in_a_single_unit_section() {
        let edit = dependency_edit(
            &["/srv/immich/media", "/srv/immich/media"],
            &["srv-immich-media.mount", "srv-immich-media.automount"],
        );
        let rendered = apply_service_mount_dependencies("[Container]\nImage=immich\n", &edit);
        assert_eq!(
            rendered,
            "[Container]\nImage=immich\n\n# mount-dependencies: core-ops\n[Unit]\n\
             RequiresMountsFor=/srv/immich/media\n\
             After=srv-immich-media.automount srv-immich-media.mount\n\
             Requires=srv-immich-media.automount srv-immich-media.mount\n"
        );
    }

    #[test]
    fn mount_dependencies_with_only_paths_render_requires_mounts_for_under_unit() {
        let rendered = apply_service_mount_dependencies(
            "[Container]\nImage=immich\n",
            &dependency_edit(&["/srv/immich/media"], &[]),
        );
        assert!(rendered.ends_with(
            "# mount-dependencies: core-ops\n[Unit]\nRequiresMountsFor=/srv/immich/media\n"
        ));
        assert!(!rendered.contains("[Service]"));
    }

    #[test]
    fn mount_dependencies_with_only_units_render_after_and_requires_under_unit() {
        let rendered = apply_service_mount_dependencies(
            "[Container]\nImage=immich\n",
            &dependency_edit(&[], &["srv-immich-media.mount"]),
        );
        assert!(rendered.ends_with(
            "# mount-dependencies: core-ops\n[Unit]\n\
             After=srv-immich-media.mount\nRequires=srv-immich-media.mount\n"
        ));
        assert!(!rendered.contains("[Service]"));
    }

    #[test]
    fn mount_dependencies_without_values_render_no_section_header() {
        let rendered = apply_service_mount_dependencies(
            "[Container]\nImage=immich\n",
            &dependency_edit(&[], &[]),
        );
        assert_eq!(
            rendered,
            "[Container]\nImage=immich\n\n# mount-dependencies: core-ops\n"
        );
    }

    #[test]
    fn timer_wanted_by_timers_target_is_installable() {
        let contents = "[Timer]\nOnCalendar=daily\n\n[Install]\nWantedBy=timers.target\n";
        assert!(is_installable_unit("site-fetch.timer", &QuadletType::Timer, contents));
    }

    #[test]
    fn native_service_wanted_by_multi_user_target_is_installable() {
        let contents = "[Service]\nExecStart=/usr/bin/sleep infinity\n\n[Install]\nWantedBy=multi-user.target\n";
        assert!(is_installable_unit("relay.service", &QuadletType::Service, contents));
    }

    #[test]
    fn unit_without_an_install_section_is_not_installable() {
        let contents = "[Path]\nPathChanged=/srv/inbox\n";
        assert!(!is_installable_unit("inbox.path", &QuadletType::Path, contents));
    }

    #[test]
    fn install_section_with_only_also_is_not_installable() {
        let contents = "[Socket]\nListenStream=80\n\n[Install]\nAlso=web-tls.socket\n";
        assert!(!is_installable_unit("web.socket", &QuadletType::Socket, contents));
    }

    #[test]
    fn container_with_an_install_section_is_not_installable() {
        let contents = "[Container]\nImage=alpha\n\n[Install]\nWantedBy=default.target\n";
        assert!(!is_installable_unit("alpha.container", &QuadletType::Container, contents));
    }

    #[test]
    fn template_timer_is_not_installable() {
        let contents = "[Timer]\nOnCalendar=daily\n\n[Install]\nWantedBy=timers.target\n";
        assert!(!is_installable_unit("backup@.timer", &QuadletType::Timer, contents));
    }

    #[test]
    fn drop_ins_and_config_payloads_are_not_installable() {
        let contents = "[Install]\nWantedBy=sockets.target\n";
        assert!(!is_installable_unit(
            "web.socket.d/10.conf",
            &QuadletType::SocketDropIn,
            contents
        ));
        assert!(!is_installable_unit("/etc/web/conf", &QuadletType::ConfigFile, contents));
    }

    #[test]
    fn whitespace_around_the_equals_sign_is_allowed() {
        let contents = "[Install]\nWantedBy = timers.target\n";
        assert!(is_installable_unit("site-fetch.timer", &QuadletType::Timer, contents));
    }

    #[test]
    fn commented_out_or_empty_assignments_do_not_count() {
        let commented = "[Install]\n# WantedBy=timers.target\n;RequiredBy=x.target\n";
        assert!(!is_installable_unit("site-fetch.timer", &QuadletType::Timer, commented));
        let empty = "[Install]\nWantedBy=\n";
        assert!(!is_installable_unit("site-fetch.timer", &QuadletType::Timer, empty));
        let reset = "[Install]\nWantedBy=timers.target\nWantedBy=\n";
        assert!(!is_installable_unit("site-fetch.timer", &QuadletType::Timer, reset));
    }

    #[test]
    fn install_keys_outside_the_install_section_do_not_count() {
        let contents = "[Unit]\nWantedBy=timers.target\n\n[Install]\nAlso=x.timer\n";
        assert!(!is_installable_unit("site-fetch.timer", &QuadletType::Timer, contents));
    }

    #[test]
    fn mounts_automounts_and_targets_with_install_are_installable() {
        let contents = "[Install]\nWantedBy=multi-user.target\n";
        assert!(is_installable_unit("srv-data.mount", &QuadletType::Mount, contents));
        assert!(is_installable_unit("srv-data.automount", &QuadletType::Automount, contents));
        assert!(is_installable_unit("ready.target", &QuadletType::Target, contents));
        let required = "[Install]\nRequiredBy=local-fs.target\n";
        assert!(is_installable_unit("srv-data.mount", &QuadletType::Mount, required));
        let alias = "[Install]\nAlias=web-alias.socket\n";
        assert!(is_installable_unit("web.socket", &QuadletType::Socket, alias));
        let upheld = "[Install]\nUpheldBy=ready.target\n";
        assert!(is_installable_unit("web.socket", &QuadletType::Socket, upheld));
    }

    #[test]
    fn template_files_are_recognized_by_a_trailing_at_in_the_stem() {
        assert!(is_template_unit_file("site-build@.container"));
        assert!(is_template_unit_file("cache@.volume"));
        assert!(is_template_unit_file("backup@.timer"));
        assert!(is_template_unit_file("site-build@.service"));
        assert!(!is_template_unit_file("site-build@main.container"));
        assert!(!is_template_unit_file("alpha.container"));
        assert!(!is_template_unit_file("/etc/site-build@/env"));
        assert!(!is_template_unit_file("/etc/x@.conf"));
        assert!(!is_template_unit_file("x@.socket.d/10.conf"));
    }

    #[test]
    fn template_runtime_units_put_the_kind_suffix_before_the_at() {
        assert_eq!(
            systemd_unit_for_quadlet_file("site-build@.container"),
            "site-build@.service"
        );
        assert_eq!(
            systemd_unit_for_quadlet_file("cache@.volume"),
            "cache-volume@.service"
        );
        assert_eq!(
            systemd_unit_for_quadlet_file("lan@.network"),
            "lan-network@.service"
        );
        assert_eq!(systemd_unit_for_quadlet_file("backup@.timer"), "backup@.timer");
        assert_eq!(
            systemd_unit_for_quadlet_file("site-build@.service"),
            "site-build@.service"
        );
        assert_eq!(
            systemd_unit_for_quadlet_file("site-build@main.container"),
            "site-build@main.service"
        );
    }

    #[test]
    fn template_instance_patterns_insert_a_glob_after_the_at() {
        assert_eq!(
            template_instance_pattern("site-build@.container").as_deref(),
            Some("site-build@*.service")
        );
        assert_eq!(
            template_instance_pattern("cache@.volume").as_deref(),
            Some("cache-volume@*.service")
        );
        assert_eq!(
            template_instance_pattern("lan@.network").as_deref(),
            Some("lan-network@*.service")
        );
        assert_eq!(
            template_instance_pattern("backup@.timer").as_deref(),
            Some("backup@*.timer")
        );
        assert_eq!(template_instance_pattern("site-build@main.container"), None);
        assert_eq!(template_instance_pattern("alpha.container"), None);
        assert_eq!(template_instance_pattern("x@.socket.d/10.conf"), None);
        assert_eq!(template_instance_pattern("/etc/x@.conf"), None);
    }

    #[test]
    fn timer_target_and_path_units_keep_their_native_extension() {
        // Codex P1 on PR #28: native systemd unit kinds (.timer,
        // .target, .path) MUST resolve to their own extension, not
        // fall through to the catch-all `.service` mapping. A
        // `backup.timer` workload runs as `backup.timer`; mapping it
        // to `backup.service` would query/start the wrong unit.
        assert_eq!(
            systemd_unit_for_quadlet_file("backup.timer"),
            "backup.timer"
        );
        assert_eq!(
            systemd_unit_for_quadlet_file("readiness.target"),
            "readiness.target"
        );
        assert_eq!(
            systemd_unit_for_quadlet_file("inbox.path"),
            "inbox.path"
        );
    }

    #[test]
    fn quadlet_kinds_resolve_to_their_runtime_units() {
        // Sanity guards for the existing arms — if these regress, the
        // controller queries the wrong runtime unit.
        assert_eq!(
            systemd_unit_for_quadlet_file("alpha.container"),
            "alpha.service"
        );
        assert_eq!(
            systemd_unit_for_quadlet_file("alpha.socket"),
            "alpha.socket"
        );
        assert_eq!(
            systemd_unit_for_quadlet_file("alpha.mount"),
            "alpha.mount"
        );
        assert_eq!(
            systemd_unit_for_quadlet_file("alpha.automount"),
            "alpha.automount"
        );
        assert_eq!(
            systemd_unit_for_quadlet_file("alpha.volume"),
            "alpha-volume.service"
        );
    }
}
