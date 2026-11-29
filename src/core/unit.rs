use std::collections::BTreeSet;
use std::path::Path;

use crate::core::types::{MountDeclaration, ServiceDependencyEdit};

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

/// The unit file that gives `unit` its own definition instead of `template`:
/// `site-build@.container` and `site-build@main.service` → `site-build@main.container`.
/// systemd loads that file, when present, instead of the template.
pub fn template_instance_unit_file(template: &str, unit: &str) -> Option<String> {
    let (prefix, suffix) = template_unit_parts(template)?;
    let instance = unit.strip_prefix(&prefix)?.strip_suffix(&suffix)?;
    let (stem, ext) = template.rsplit_once('.')?;
    Some(format!("{stem}{instance}.{ext}"))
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

    let requires_mounts_for = join_values(&edit.requires_mounts_for);
    if !requires_mounts_for.is_empty() {
        result.push_str("[Service]\n");
        result.push_str(&format!("RequiresMountsFor={}\n", requires_mounts_for));
    }

    let after_units = join_values(&edit.after_units);
    let requires_units = join_values(&edit.requires_units);
    if !after_units.is_empty() || !requires_units.is_empty() {
        result.push_str("[Unit]\n");
        if !after_units.is_empty() {
            result.push_str(&format!("After={}\n", after_units));
        }
        if !requires_units.is_empty() {
            result.push_str(&format!("Requires={}\n", requires_units));
        }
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
        is_template_unit_file, systemd_unit_for_quadlet_file, template_instance_pattern,
        template_instance_unit_file,
    };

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

    #[test]
    fn template_instance_unit_files_insert_the_instance_after_the_at() {
        assert_eq!(
            template_instance_unit_file("site-build@.container", "site-build@main.service"),
            Some("site-build@main.container".to_string())
        );
        assert_eq!(
            template_instance_unit_file("backup@.timer", "backup@daily.timer"),
            Some("backup@daily.timer".to_string())
        );
        assert_eq!(
            template_instance_unit_file("lan@.network", "lan-network@main.service"),
            Some("lan@main.network".to_string())
        );
        assert_eq!(template_instance_unit_file("site-build@.container", "other@main.service"), None);
        assert_eq!(template_instance_unit_file("alpha.container", "alpha.service"), None);
    }
}
