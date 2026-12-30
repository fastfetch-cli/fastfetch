//! `de` module: desktop environment from the shared WM/DE detection
//! (displayserver.rs), with version detection ported from
//! detection/de/de_linux.c.

use crate::{
    modules::displayserver,
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    process::{self, OutputStream, StdinMode},
    util,
};

/// Maps XDG_CURRENT_DESKTOP tokens to display names, matching fastfetch.
const DESKTOPS: &[(&str, &str)] = &[
    ("GNOME", "GNOME"),
    ("KDE", "KDE Plasma"),
    ("plasma", "KDE Plasma"),
    ("X-Cinnamon", "Cinnamon"),
    ("Cinnamon", "Cinnamon"),
    ("XFCE", "Xfce"),
    ("MATE", "MATE"),
    ("LXQt", "LXQt"),
    ("LXDE", "LXDE"),
    ("Budgie", "Budgie"),
    ("COSMIC", "COSMIC"),
    ("Hyprland", "Hyprland"),
    ("sway", "Sway"),
    ("Unity", "Unity"),
    ("Pantheon", "Pantheon"),
    ("Deepin", "Deepin"),
];

/// kdeVersionMatchesSession: a candidate must be the session major
/// itself ("6") or start with it followed by a dot ("6.3.6").
fn kde_version_matches_session(version: &str, session_major: Option<&str>) -> bool {
    let Some(session_major) = session_major.filter(|m| !m.is_empty()) else {
        return true;
    };
    let major_len = session_major.bytes().take_while(u8::is_ascii_digit).count();
    if major_len == 0 || major_len != session_major.len() {
        // Not a plain major version (e.g. "6.0" or "v6"): keep old behavior.
        return true;
    }
    version.len() >= major_len
        && version.as_bytes()[..major_len] == *session_major.as_bytes()
        && (version.len() == major_len || version.as_bytes()[major_len] == b'.')
}

fn read_kde_version(path: &std::path::Path, session_major: Option<&str>, fallback: &mut Option<String>) -> Option<String> {
    let content = util::read_file(path.to_str()?)?;
    let version = content
        .lines()
        .find_map(|line| util::parse_prop_line(line, "X-KDE-PluginInfo-Version ="))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())?;
    if kde_version_matches_session(&version, session_major) {
        return Some(version);
    }
    if fallback.is_none() {
        *fallback = Some(version);
    }
    None
}

/// getKDE: installed session files can be stale; match the running
/// session's major from KDE_SESSION_VERSION, then trust `plasmashell
/// --version`, then fall back to the first mismatched file.
fn kde_version(timeout_ms: i32) -> Option<String> {
    const SESSION_FILES: &[(&str, bool)] = &[
        ("/usr/share/wayland-sessions/plasma.desktop", false),
        ("/usr/share/xsessions/plasmax11.desktop", false),
        ("xsessions/plasma.desktop", true),
        ("xsessions/plasma5.desktop", true),
        ("wayland-sessions/plasmawayland.desktop", true),
        ("wayland-sessions/plasmawayland5.desktop", true),
    ];
    let session_major = std::env::var("KDE_SESSION_VERSION").ok();
    let session_major = session_major.as_deref();
    let mut fallback = None;
    for (path, search_data_dirs) in SESSION_FILES {
        if !*search_data_dirs {
            if let Some(version) = read_kde_version(std::path::Path::new(path), session_major, &mut fallback) {
                return Some(version);
            }
            continue;
        }
        for data_dir in util::data_dirs() {
            if let Some(version) = read_kde_version(&data_dir.join(path), session_major, &mut fallback) {
                return Some(version);
            }
        }
    }
    if let Ok(output) = process::run(
        &["plasmashell", "--version"],
        OutputStream::Stdout,
        StdinMode::Inherit,
        timeout_ms,
    ) && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.output);
        let first = util::first_line(&stdout).trim();
        if let Some(version) = first.split_whitespace().next_back()
            && !version.is_empty()
        {
            return Some(version.to_string());
        }
    }
    fallback
}

/// ffDetectDEVersion for the desktops this port supports; the GNOME and
/// Cinnamon sources match upstream, the rest spawn the DE binary like
/// upstream's fallback.
fn de_version(timeout_ms: i32, name: &str) -> Option<String> {
    if name == "KDE Plasma" {
        return kde_version(timeout_ms);
    }
    if name == "Cinnamon"
        && let Ok(value) = std::env::var("CINNAMON_VERSION")
        && !value.is_empty()
    {
        return Some(value);
    }

    // fastfetch's getGnomeByDbus: "GNOME Shell 51.1" -> "51.1" without
    // paying for a gnome-shell process.
    if matches!(name, "GNOME" | "GNOME Classic")
        && let Some(version) = crate::dbus::get_property_string(
            timeout_ms,
            "org.gnome.Shell",
            "/org/gnome/Shell",
            "org.gnome.Shell",
            "ShellVersion",
        )
    {
        return Some(version);
    }

    let (program, args): (&str, &[&str]) = match name {
        "GNOME" | "GNOME Classic" => ("gnome-shell", &["--version"]),
        "Xfce4" | "Xfce" => ("xfce4-session", &["--version"]),
        "Mate" | "MATE" => ("mate-session", &["--version"]),
        "LXQt" => ("lxqt-session", &["--version"]),
        "Budgie" => ("budgie-desktop", &["--version"]),
        _ => return None,
    };

    let mut argv = Vec::with_capacity(args.len() + 1);
    argv.push(program);
    argv.extend_from_slice(args);
    let output = process::run(&argv, OutputStream::Stdout, StdinMode::Inherit, timeout_ms).ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.output);
    let first = util::first_line(&stdout).trim();
    // "GNOME Shell 51.1" -> "51.1"; "plasmashell 6.1.4" -> "6.1.4"
    first.split_whitespace().next_back().map(str::to_string)
}

/// The pretty DE name without version detection; shared by the qt/gtk
/// modules for their per-desktop settings sources. Returns the raw token
/// lowercased when it is not a known desktop.
pub fn detect() -> Option<&'static str> {
    let raw = std::env::var("XDG_CURRENT_DESKTOP").ok()?;
    let token = raw.split(':').next()?;
    if token.is_empty() {
        return None;
    }
    DESKTOPS
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(token))
        .map(|(_, pretty)| *pretty)
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let ds = displayserver::connect();
    if ds.de_pretty_name.is_empty() {
        // "No DE found" is an error row, hidden by default.
        return Vec::new();
    }

    // Upstream detects the version before branching on outputFormat.
    let version = de_version(instance.processing_timeout, &ds.de_pretty_name);
    let Some(format) = crate::modules::entry_format(instance.entry) else {
        let mut value = ds.de_pretty_name.clone();
        if let Some(version) = version.as_deref() {
            value.push(' ');
            value.push_str(version);
        }
        return vec![Row::new(instance.display_name("de"), value)];
    };

    let version = version.unwrap_or_default();
    let args = [
        crate::format_args::FormatArg { name: "process-name", value: crate::format_args::ArgValue::Str(&ds.de_process_name) },
        crate::format_args::FormatArg { name: "pretty-name", value: crate::format_args::ArgValue::Str(&ds.de_pretty_name) },
        crate::format_args::FormatArg { name: "version", value: crate::format_args::ArgValue::Str(&version) },
    ];
    let rendered = crate::format_args::parse_format_string(format, &args, args.len() as u32, &crate::format_args::EngineEnv::new(instance));
    vec![Row::new(instance.display_name("de"), rendered)]
}

/// ffGenerateDEJsonResult: process and pretty names from the shared
/// detection plus ffDetectDEVersion.
pub fn json(instance: &Instance) -> JsonOutcome {
    let ds = displayserver::connect();
    if ds.de_pretty_name.is_empty() {
        return JsonOutcome::Error("No DE found".to_string());
    }
    let mut result = Json::obj();
    result.push("processName", ds.de_process_name.clone());
    result.push("prettyName", ds.de_pretty_name.clone());
    result.push("version", de_version(instance.processing_timeout, &ds.de_pretty_name).unwrap_or_default());
    JsonOutcome::Result(result)
}
