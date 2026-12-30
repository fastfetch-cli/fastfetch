//! `os` module: the os-release/lsb-release identity, ported from
//! detection/os/os_linux.c. The JSON result is the parsed struct verbatim;
//! the default text output builds the pretty name when PRETTY_NAME is
//! missing (buildOutputDefault) and appends the architecture when absent.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    platform, util,
};

#[derive(Default)]
pub struct OsResult {
    build_id: String,
    codename: String,
    id: String,
    id_like: String,
    name: String,
    pretty_name: String,
    variant: String,
    variant_id: String,
    version: String,
    version_id: String,
}

impl OsResult {
    /// Whether a key was parsed already; ffParsePropFileValues leaves the
    /// first occurrence standing.
    fn set(&mut self, key: &str, value: &str) {
        let target = match key {
            "PRETTY_NAME" => &mut self.pretty_name,
            "NAME" => &mut self.name,
            "ID" => &mut self.id,
            "ID_LIKE" => &mut self.id_like,
            "VARIANT" => &mut self.variant,
            "VARIANT_ID" => &mut self.variant_id,
            "VERSION" => &mut self.version,
            "VERSION_ID" => &mut self.version_id,
            "VERSION_CODENAME" | "CODENAME" => &mut self.codename,
            "BUILD_ID" => &mut self.build_id,
            _ => return,
        };
        if target.is_empty() {
            *target = value.to_string();
        }
    }

    fn parse(&mut self, content: &str, keys: &[&str]) {
        for (key, value) in util::parse_kv(content) {
            if keys.contains(&key) {
                self.set(key, value);
            }
        }
    }
}

/// parseOsRelease's query list.
fn parse_os_release(path: &str, result: &mut OsResult) -> bool {
    match util::read_file(path) {
        Some(content) => {
            result.parse(
                &content,
                &[
                    "PRETTY_NAME",
                    "NAME",
                    "ID",
                    "ID_LIKE",
                    "VARIANT",
                    "VARIANT_ID",
                    "VERSION",
                    "VERSION_ID",
                    "VERSION_CODENAME",
                    "CODENAME",
                    "BUILD_ID",
                ],
            );
            true
        },
        None => false,
    }
}

/// parseLsbRelease maps DISTRIB_* onto different fields.
fn parse_lsb_release(path: &str, result: &mut OsResult) -> bool {
    let Some(content) = util::read_file(path) else {
        return false;
    };
    for (key, value) in util::parse_kv(&content) {
        let target = match key {
            "DISTRIB_ID" => &mut result.id,
            "DISTRIB_DESCRIPTION" => &mut result.pretty_name,
            "DISTRIB_RELEASE" => &mut result.version,
            "DISTRIB_CODENAME" => &mut result.codename,
            _ => continue,
        };
        if target.is_empty() {
            *target = value.to_string();
        }
    }
    true
}

impl OsResult {
    /// detectOS: os-release, then lsb-release for gaps, then
    /// /usr/lib/os-release for more. (Bedrock and the HarmonyOS fallback
    /// need no porting: bedrock installs are not detectable here and the
    /// HarmonyOS branch keys off sysname.)
    pub(crate) fn detect() -> OsResult {
        // Android has no os-release files; upstream reads system properties
        // in os_android.c instead.
        #[cfg(target_os = "android")]
        {
            return detect_android();
        }
        #[allow(unreachable_code)]
        let mut os = OsResult::default();
        parse_os_release("/etc/os-release", &mut os);
        if os.id.is_empty() || os.version.is_empty() || os.pretty_name.is_empty() || os.codename.is_empty() {
            parse_lsb_release("/etc/lsb-release", &mut os);
        }
        if os.id.is_empty() || os.name.is_empty() || os.pretty_name.is_empty() {
            parse_os_release("/usr/lib/os-release", &mut os);
        }
        apply_distro_quirks(&mut os);
        os
    }

    /// Logo detection consumes the same quirked identity as the OS module,
    /// so a Kubuntu or Fedora Silverblue fixture picks its own logo.
    pub(crate) fn identity(&self) -> (Option<String>, Option<String>, Vec<String>) {
        let id = (!self.id.is_empty()).then(|| self.id.to_lowercase());
        // Upstream's logoGetBuiltinDetected tries os->name (the NAME
        // field, possibly quirk-rewritten), not the pretty name: a
        // versioned pretty name like "Rhino Linux 2024.2" can never
        // match a logo entry, while the quirked name "Rhino Linux" does.
        let name = (!self.name.is_empty()).then(|| self.name.clone());
        let id_like = self
            .id_like
            .split_whitespace()
            .map(|value| value.to_lowercase())
            .collect();
        (id, name, id_like)
    }
}

/// Android version-history codenames (os_android.c). The major version is
/// the leading digit run of `ro.build.version.release`.
#[allow(dead_code)]
fn android_codename_for(version: &str) -> Option<&'static str> {
    let mut major: u32 = 0;
    for c in version.chars().take_while(|c| c.is_ascii_digit()) {
        major = major * 10 + (c as u32 - '0' as u32);
    }
    Some(match major {
        17 => "Cinnamon Bun",
        16 => "Baklava",
        15 => "Vanilla Ice Cream",
        14 => "Upside Down Cake",
        13 => "Tiramisu",
        12 => "Snow Cone",
        11 => "Red Velvet Cake",
        10 => "Quince Tart",
        9 => "Pie",
        8 => "Oreo",
        7 => "Nougat",
        6 => "Marshmallow",
        5 => "Lollipop",
        _ => return None,
    })
}

/// os_android.c: name/id are static, version and build id come from system
/// properties, and prettyName stays empty (the text output composes
/// "Android <codename> <version>" from the separate fields).
#[cfg(target_os = "android")]
fn detect_android() -> OsResult {
    let version = util::android_property("ro.build.version.release").unwrap_or_default();
    let codename = android_codename_for(&version)
        .map(str::to_string)
        .or_else(|| util::android_property("ro.build.version.codename"))
        .unwrap_or_default();
    OsResult {
        name: "Android".to_string(),
        id: "android".to_string(),
        version_id: version.clone(),
        version,
        codename,
        build_id: util::android_property("ro.build.id").unwrap_or_default(),
        ..Default::default()
    }
}

/// fastfetch's `ffDetectOSImpl` adjusts a few distro identities after parsing
/// os-release. Port the deterministic parts: Ubuntu's pretty name, Debian's
/// version from `/etc/debian_version`, Fedora Atomic variants, LMDE and Astra.
/// File- and subprocess-based flavour detection on exotic Ubuntu/Debian spins
/// is intentionally not reproduced.
fn apply_distro_quirks(os: &mut OsResult) {
    if os.id == "ubuntu" {
        if !apply_ubuntu_flavour(os) && !os.pretty_name.ends_with(" (development branch)") {
            // VERSION carries the codename on Ubuntu, e.g.
            // "24.04 LTS (Noble Numbat)"; PRETTY_NAME does not.
            os.pretty_name = format!("{} {}", os.name, os.version);
        }
    } else if os.id == "debian" {
        if let Some(content) = util::read_file("/etc/debian_version") {
            let version = content.trim();
            if !version.is_empty() {
                os.version_id = version.to_string();
                os.pretty_name = format!("{} {} ({})", os.name, version, os.codename);
            }
        }
    } else if os.id == "fedora"
        && ["coreos", "kinoite", "sericea", "silverblue", "aurora"].contains(&os.variant_id.as_str())
    {
        os.id = format!("{}-{}", os.id, os.variant_id);
        os.id_like = "fedora".to_string();
    } else if os.id == "linuxmint" && os.name == "LMDE" {
        os.id = "lmde".to_string();
        os.id_like = "linuxmint".to_string();
    } else if os.id == "astra" {
        if os.version.is_empty() {
            os.version = os.version_id.split('_').next().unwrap_or_default().to_string();
        }
        if !os.version.is_empty() {
            os.pretty_name.push(' ');
            os.pretty_name.push_str(&os.version);
        }
    }
}

/// Kubuntu's Xsession hook adds its shared settings directory to XDG_CONFIG_DIRS
/// for every X11 session. It only reaches here via the XDG_CONFIG_DIRS fallback, so
/// ignore that directory itself; a later kubuntu entry or a path like xdg-kubuntu counts.
fn contains_kubuntu_keyword(desktop: &str) -> bool {
    let lower = desktop.to_ascii_lowercase();
    const SETTINGS: &str = "kubuntu-default-settings";
    let mut search = 0;
    while let Some(pos) = lower[search..].find("kubuntu") {
        let abs = search + pos;
        let rest = &lower[abs..];
        if !rest.starts_with(SETTINGS) {
            return true;
        }
        let next = rest.as_bytes().get(SETTINGS.len()).copied().unwrap_or(0);
        if next != b'/' && next != b':' && next != 0 {
            return true;
        }
        search = abs + SETTINGS.len();
    }
    false
}

/// The env-driven part of fastfetch's `getUbuntuFlavour`. Returns true when
/// the pretty name must be left alone; false means the caller recomputes it
/// with the flavour's NAME.
fn apply_ubuntu_flavour(os: &mut OsResult) -> bool {
    if os.pretty_name.starts_with("Armbian") {
        os.name = "Armbian".to_string();
        os.id_like = std::mem::take(&mut os.id);
        os.id = "armbian".to_string();
        os.version_id.clear();
        // ffStrbufFirstIndexC(' ') + 1; no space (just "Armbian") leaves it empty.
        if let Some(start) = os.pretty_name.find(' ').map(|i| i + 1)
            && start < os.pretty_name.len()
        {
            let end = os.pretty_name[start..]
                .find(' ')
                .map_or(os.pretty_name.len(), |i| start + i);
            os.version_id = os.pretty_name[start..end].to_string();
        }
        return true;
    }
    for (prefix, name, id) in [
        ("Linux Lite ", "Linux Lite", "linuxlite"),
        ("Rhino Linux ", "Rhino Linux", "rhinolinux"),
        // Upstream's VanillaOS branch sets only id/idLike; the name
        // stays whatever the NAME field said ("Vanilla OS").
        ("VanillaOS ", "", "vanilla"),
    ] {
        if os.pretty_name.starts_with(prefix) {
            if !name.is_empty() {
                os.name = name.to_string();
            }
            os.id = id.to_string();
            os.id_like = "ubuntu".to_string();
            if prefix != "VanillaOS " {
                os.version_id = os.pretty_name[prefix.len()..].to_string();
            }
            return true;
        }
    }
    let xdg_config_dirs = std::env::var("XDG_CONFIG_DIRS").ok().filter(|v| !v.is_empty());
    let env_nonempty = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let desktop = env_nonempty("XDG_CURRENT_DESKTOP")
        .or_else(|| env_nonempty("XDG_SESSION_DESKTOP"))
        .or_else(|| env_nonempty("DESKTOP_SESSION"))
        .or_else(|| xdg_config_dirs.clone());
    let Some(desktop) = desktop else {
        return false;
    };

    let contains_ign = |haystack: &str, needle: &str| {
        haystack.to_ascii_lowercase().contains(&needle.to_ascii_lowercase())
    };
    // Session names also occur on plain Ubuntu, so require a flavor-specific marker file.
    type Flavour = (&'static str, Option<&'static str>, bool, &'static str, &'static str, &'static str);
    let flavours: &[Flavour] = &[
        ("kde", Some("plasma"), true, "/usr/share/kubuntu-default-settings/settings.ini", "Kubuntu", "kubuntu"),
        ("xfce", Some("xubuntu"), false, "/usr/share/xsessions/xubuntu.desktop", "Xubuntu", "xubuntu"),
        ("lxqt", Some("lubuntu"), false, "/usr/share/xsessions/Lubuntu.desktop", "Lubuntu", "lubuntu"),
        ("budgie", None, false, "/usr/share/glib-2.0/schemas/25_budgie-desktop-environment.gschema.override", "Ubuntu Budgie", "ubuntu-budgie"),
        ("cinnamon", None, false, "/usr/share/glib-2.0/schemas/10_ubuntucinnamon-environment.gschema.override", "Ubuntu Cinnamon", "ubuntu-cinnamon"),
        ("mate", None, false, "/usr/share/glib-2.0/schemas/30_ubuntu-mate.gschema.override", "Ubuntu MATE", "ubuntu-mate"),
        ("ukui", None, false, "/usr/share/glib-2.0/schemas/20_ubuntukylin-default-settings.gschema.override", "Ubuntu Kylin", "ubuntu-kylin"),
        ("sway", None, false, "/usr/share/sway/scripts/first-empty-workspace.py", "Ubuntu Sway", "ubuntu-sway"),
        ("unity", None, false, "/usr/share/glib-2.0/schemas/20_ubuntu-unity.gschema.override", "Ubuntu Unity", "ubuntu-unity"),
    ];
    for (keyword, alt_keyword, kubuntu_extra, marker, name, id) in flavours {
        let matched = contains_ign(&desktop, keyword)
            || alt_keyword.is_some_and(|alt| contains_ign(&desktop, alt))
            || (*kubuntu_extra && contains_kubuntu_keyword(&desktop));
        if matched && std::path::Path::new(marker).is_file() {
            os.name = (*name).to_string();
            os.id = (*id).to_string();
            os.id_like = "ubuntu".to_string();
            return false;
        }
    }

    if xdg_config_dirs.as_deref().is_some_and(|dirs| dirs.contains("touch")) {
        os.name = "Ubuntu Touch".to_string();
        os.id = "ubuntu-touch".to_string();
        os.id_like = "ubuntu".to_string();
        return false;
    }
    false
}

/// buildOutputDefault: the name when PRETTY_NAME is missing.
fn build_output_default(os: &OsResult, sysname: &str) -> String {
    let mut result = if !os.name.is_empty() {
        os.name.clone()
    } else if !os.pretty_name.is_empty() {
        os.pretty_name.clone()
    } else if !os.id.is_empty() {
        os.id.clone()
    } else {
        sysname.to_string()
    };

    let contains_ign_case = |haystack: &str, needle: &str| haystack.to_lowercase().contains(&needle.to_lowercase());

    if !os.codename.is_empty() && !contains_ign_case(&result, &os.codename) {
        result.push(' ');
        result.push_str(&os.codename);
    }
    if !os.version_id.is_empty() && !contains_ign_case(&result, &os.version_id) {
        result.push(' ');
        result.push_str(&os.version_id);
    } else if os.version_id.is_empty() && !os.version.is_empty() && !contains_ign_case(&result, &os.version) {
        result.push(' ');
        result.push_str(&os.version);
    }
    if !os.variant.is_empty() && !contains_ign_case(&result, &os.variant) {
        result.push_str(&format!(" ({})", os.variant));
    } else if os.variant.is_empty() && !os.variant_id.is_empty() && !contains_ign_case(&result, &os.variant_id) {
        result.push_str(&format!(" ({})", os.variant_id));
    }
    result
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let os = OsResult::detect();
    if os.name.is_empty() && os.pretty_name.is_empty() && os.id.is_empty() {
        // "Could not detect OS" is an error row, hidden by default.
        return Vec::new();
    }

    let sysinfo = &platform::platform().sysinfo;
    let architecture = &sysinfo.architecture;
    // os.c prebuilds the custom key against [sysname, name, icon,
    // module-name]; `name` is the raw NAME field, not the composed value
    // printed on the right-hand side.
    let key_args = vec![
        crate::modules::RowKeyArg::text("sysname", sysinfo.name.clone()),
        crate::modules::RowKeyArg::text("name", os.name.clone()),
    ];
    if let Some(format) = crate::modules::entry_format(instance.entry) {
        let args = [
            crate::format_args::FormatArg { name: "sysname", value: crate::format_args::ArgValue::Str(&sysinfo.name) },
            crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&os.name) },
            crate::format_args::FormatArg { name: "pretty-name", value: crate::format_args::ArgValue::Str(&os.pretty_name) },
            crate::format_args::FormatArg { name: "id", value: crate::format_args::ArgValue::Str(&os.id) },
            crate::format_args::FormatArg { name: "id-like", value: crate::format_args::ArgValue::Str(&os.id_like) },
            crate::format_args::FormatArg { name: "variant", value: crate::format_args::ArgValue::Str(&os.variant) },
            crate::format_args::FormatArg { name: "variant-id", value: crate::format_args::ArgValue::Str(&os.variant_id) },
            crate::format_args::FormatArg { name: "version", value: crate::format_args::ArgValue::Str(&os.version) },
            crate::format_args::FormatArg { name: "version-id", value: crate::format_args::ArgValue::Str(&os.version_id) },
            crate::format_args::FormatArg { name: "codename", value: crate::format_args::ArgValue::Str(&os.codename) },
            crate::format_args::FormatArg { name: "build-id", value: crate::format_args::ArgValue::Str(&os.build_id) },
            crate::format_args::FormatArg { name: "arch", value: crate::format_args::ArgValue::Str(architecture) },
            crate::format_args::FormatArg { name: "kernel-release", value: crate::format_args::ArgValue::Str(&sysinfo.release) },
        ];
        let rendered = crate::format_args::parse_format_string(
            format, &args, args.len() as u32, &crate::format_args::EngineEnv::new(instance));
        return vec![Row::new(instance.display_name("os"), rendered).with_key_args(key_args)];
    }
    let mut value = if !os.pretty_name.is_empty() {
        os.pretty_name.clone()
    } else {
        build_output_default(&os, &sysinfo.name)
    };
    if !value.to_lowercase().contains(&architecture.to_lowercase()) {
        value.push(' ');
        value.push_str(architecture);
    }
    vec![Row::new(instance.display_name("os"), value).with_key_args(key_args)]
}

/// ffGenerateOSJsonResult: all ten fields, empty ones included.
pub fn json(_instance: &Instance) -> JsonOutcome {
    let os = OsResult::detect();
    if os.name.is_empty() && os.pretty_name.is_empty() && os.id.is_empty() {
        return JsonOutcome::Error("Could not detect OS".to_string());
    }
    let mut result = Json::obj();
    result.push("buildID", os.build_id);
    result.push("codename", os.codename);
    result.push("id", os.id);
    result.push("idLike", os.id_like);
    result.push("name", os.name);
    result.push("prettyName", os.pretty_name);
    result.push("variant", os.variant);
    result.push("variantID", os.variant_id);
    result.push("version", os.version);
    result.push("versionID", os.version_id);
    JsonOutcome::Result(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arch_appended_only_when_missing() {
        let arch = "x86_64";
        // a name mentioning the arch stays untouched
        assert!("Arch Linux x86_64".to_ascii_lowercase().contains(&arch.to_ascii_lowercase()));
        // otherwise it gets appended with a space, like fastfetch
        assert_eq!(format!("Arch Linux {arch}"), "Arch Linux x86_64");
    }

    #[test]
    fn build_output_default_appends_missing_parts() {
        let os = OsResult {
            name: "Debian GNU/Linux".into(),
            version_id: "12".into(),
            ..Default::default()
        };
        assert_eq!(build_output_default(&os, "Linux"), "Debian GNU/Linux 12");

        // version_id present but already contained: nothing appended
        let os = OsResult {
            name: "Debian 12".into(),
            version_id: "12".into(),
            ..Default::default()
        };
        assert_eq!(build_output_default(&os, "Linux"), "Debian 12");
    }

    #[test]
    fn vanillaos_flavour_keeps_parsed_name_and_identity_uses_name() {
        // Upstream's VanillaOS branch only rewrites id/idLike; the
        // NAME field ("Vanilla OS") survives.
        let mut os = OsResult {
            name: "Vanilla OS".into(),
            pretty_name: "VanillaOS 24.10".into(),
            id: "ubuntu".into(),
            id_like: "debian".into(),
            ..Default::default()
        };
        assert!(apply_ubuntu_flavour(&mut os));
        assert_eq!(os.name, "Vanilla OS");
        assert_eq!(os.id, "vanilla");
        assert_eq!(os.id_like, "ubuntu");

        // The logo identity carries the (quirked) name, not the
        // versioned pretty name, so "Rhino Linux" can match its logo
        // entry while "Rhino Linux 2024.2" never could.
        let os = OsResult {
            name: "Rhino Linux".into(),
            pretty_name: "Rhino Linux 2024.2".into(),
            id: "rhinolinux".into(),
            id_like: "ubuntu".into(),
            ..Default::default()
        };
        let (id, name, like) = os.identity();
        assert_eq!(id.as_deref(), Some("rhinolinux"));
        assert_eq!(name.as_deref(), Some("Rhino Linux"));
        assert_eq!(like, ["ubuntu"]);
    }

    #[test]
    fn first_occurrence_of_a_key_wins() {
        let mut os = OsResult::default();
        os.parse("ID=arch\nID=other\n", &["ID"]);
        assert_eq!(os.id, "arch");
    }

    #[test]
    fn ubuntu_pretty_name_includes_the_codename_from_version() {
        let mut os = OsResult {
            id: "ubuntu".into(),
            name: "Ubuntu".into(),
            version: "24.04 LTS (Noble Numbat)".into(),
            version_id: "24.04".into(),
            pretty_name: "Ubuntu 24.04 LTS".into(),
            ..Default::default()
        };
        apply_distro_quirks(&mut os);
        assert_eq!(os.pretty_name, "Ubuntu 24.04 LTS (Noble Numbat)");
    }

    #[test]
    fn ubuntu_development_branch_keeps_its_pretty_name() {
        let mut os = OsResult {
            id: "ubuntu".into(),
            name: "Ubuntu".into(),
            version: "25.04 (development branch)".into(),
            pretty_name: "Ubuntu 25.04 (development branch)".into(),
            ..Default::default()
        };
        apply_distro_quirks(&mut os);
        assert_eq!(os.pretty_name, "Ubuntu 25.04 (development branch)");
    }

    #[test]
    fn android_codenames_follow_the_version_history_table() {
        assert_eq!(android_codename_for("15"), Some("Vanilla Ice Cream"));
        assert_eq!(android_codename_for("14"), Some("Upside Down Cake"));
        assert_eq!(android_codename_for("9"), Some("Pie"));
        // Dotted releases key off the leading major version.
        assert_eq!(android_codename_for("8.1.0"), Some("Oreo"));
        assert_eq!(android_codename_for("REL"), None);
        assert_eq!(android_codename_for(""), None);
    }

    #[test]
    fn fedora_atomic_variants_extend_the_id() {
        let mut os = OsResult {
            id: "fedora".into(),
            variant_id: "silverblue".into(),
            ..Default::default()
        };
        apply_distro_quirks(&mut os);
        assert_eq!(os.id, "fedora-silverblue");
        assert_eq!(os.id_like, "fedora");
    }
}
