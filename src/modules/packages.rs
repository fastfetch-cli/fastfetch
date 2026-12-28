//! `packages` module: installed package counts across package managers,
//! detected from on-disk databases without spawning any process. The JSON
//! result emits `all` plus every manager count above zero, in
//! ffGeneratePackagesJsonResult's alphabetical field order.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    process::{self, OutputStream, StdinMode},
    util,
};

mod sqlite;

/// Counts subdirectories of a directory (0 when missing).
fn count_subdirs(path: &str) -> u64 {
    std::fs::read_dir(path)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
                .count() as u64
        })
        .unwrap_or(0)
}

/// Counts directories two levels deep, e.g. /var/db/pkg/<category>/<package>.
fn count_nested_dirs(path: &str) -> u64 {
    std::fs::read_dir(path)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
                .map(|entry| count_subdirs(entry.path().to_str().unwrap_or("")))
                .sum()
        })
        .unwrap_or(0)
}

/// Counts files with the given extension (0 when missing).
fn count_files_with_ext(path: &str, ext: &str) -> u64 {
    std::fs::read_dir(path)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.path().extension().is_some_and(|e| e == ext))
                .count() as u64
        })
        .unwrap_or(0)
}

/// Counts regular files (following symlinks) in a directory (0 when missing).
fn count_regular_files(path: &str) -> u64 {
    std::fs::read_dir(path)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
                .filter(|entry| std::fs::metadata(entry.path()).is_ok_and(|meta| meta.is_file()))
                .count() as u64
        })
        .unwrap_or(0)
}

/// getNixPackagesImpl: count valid requisites of a Nix profile through
/// nix-store; any failure yields 0.
fn nix_valid_pkg(path: &str) -> bool {
    if !std::path::Path::new(path).is_dir() {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.starts_with("nixos-system-nixos-")
        || name.ends_with("-doc")
        || name.ends_with("-man")
        || name.ends_with("-info")
        || name.ends_with("-dev")
        || name.ends_with("-bin")
    {
        return false;
    }
    let mut state = 0u8; // 0 START, 1 DIGIT, 2 DOT, 3 MATCH
    for c in name.bytes() {
        match state {
            0 => {
                if c.is_ascii_digit() {
                    state = 1;
                }
            },
            1 => {
                if c.is_ascii_digit() {
                } else if c == b'.' {
                    state = 2;
                } else {
                    state = 0;
                }
            },
            2 => {
                state = if c.is_ascii_digit() { 3 } else { 0 };
            },
            _ => {},
        }
    }
    state == 3
}

fn nix_query(timeout_ms: i32, path: &str, flag: &str) -> Option<String> {
    let output = process::run(
        &["nix-store", "--query", flag, path],
        OutputStream::Stdout,
        StdinMode::Inherit,
        timeout_ms,
    )
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.output).into_owned();
    let trimmed = stdout.trim_end().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn nix_packages(timeout_ms: i32, path: &str) -> u64 {
    if !std::path::Path::new(path).is_dir() {
        return 0;
    }
    if nix_query(timeout_ms, path, "--hash").is_none() {
        return 0;
    }
    let Some(requisites) = nix_query(timeout_ms, path, "--requisites") else {
        return 0;
    };
    requisites.lines().filter(|line| nix_valid_pkg(line)).count() as u64
}

/// ffPackagesGetNixUser: home/.nix-profile, XDG state profile and
/// /etc/profiles/per-user/<user>, deduplicated by resolved path (and
/// against the default profile for root).
fn nix_user_packages(timeout_ms: i32) -> u64 {
    let platform = crate::platform::platform();
    let home_profile = format!("{}.nix-profile", platform.home_dir);
    let state_profile = match std::env::var("XDG_STATE_HOME").ok().filter(|v| !v.is_empty()) {
        Some(mut dir) => {
            if !dir.ends_with('/') {
                dir.push('/');
            }
            format!("{dir}nix/profile")
        },
        None => format!("{}.local/state/nix/profile", platform.home_dir),
    };
    let per_user_profile = format!("/etc/profiles/per-user/{}", platform.user_name);
    let profiles = [home_profile, state_profile, per_user_profile];
    let mut resolved: Vec<String> = Vec::new();
    if let Ok(default) = std::fs::canonicalize("/nix/var/nix/profiles/default") {
        resolved.push(default.to_string_lossy().into_owned());
    }
    let mut count = 0u64;
    for profile in profiles {
        let Ok(real) = std::fs::canonicalize(&profile) else {
            continue;
        };
        let real = real.to_string_lossy().into_owned();
        if resolved.contains(&real) {
            continue;
        }
        count += nix_packages(timeout_ms, &real);
        resolved.push(real);
    }
    count
}

/// Counts lines starting with a prefix in a database file (0 when missing).
fn count_prefixed_lines(path: &str, prefix: &str) -> u64 {
    util::read_file(path)
        .map(|content| content.lines().filter(|line| line.starts_with(prefix)).count() as u64)
        .unwrap_or(0)
}

/// fastfetch's getFlatpakAppPackages: app dirs with a live `current` link.
fn flatpak_app_packages(base: &str) -> u64 {
    std::fs::read_dir(format!("{base}/app"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
                .filter(|entry| entry.path().join("current").exists())
                .count() as u64
        })
        .unwrap_or(0)
}

/// fastfetch's getFlatpakRuntimePackages: version dirs under
/// runtime/<name>/<arch>/, skipping .Locale/.Debug components.
fn flatpak_runtime_packages(base: &str) -> u64 {
    std::fs::read_dir(format!("{base}/runtime"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
                .filter(|entry| {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    !name.ends_with(".Locale") && !name.ends_with(".Debug")
                })
                .map(|entry| count_nested_dirs(&entry.path().to_string_lossy()))
                .sum()
        })
        .unwrap_or(0)
}

/// The manager counts ffDetectPackages fills; only the managers this port
/// detects are listed, the rest stay 0. `all` is their sum.
#[derive(Default)]
pub struct PackagesResult {
    dpkg: u64,
    flatpak_system: u64,
    flatpak_user: u64,
    pacman: u64,
    apk: u64,
    appimage: u64,
    emerge: u64,
    snap: u64,
    tce: u64,
    nix_default: u64,
    nix_system: u64,
    nix_user: u64,
    rpm: u64,
    rum: u64,
    pacman_branch: String,
}

impl PackagesResult {
    /// result->all += ((uint32_t*) result)[i]: the sum of every count.
    fn all(&self) -> u64 {
        self.dpkg
            + self.flatpak_system
            + self.flatpak_user
            + self.pacman
            + self.apk
            + self.appimage
            + self.emerge
            + self.snap
            + self.tce
            + self.nix_default
            + self.nix_system
            + self.nix_user
            + self.rpm
            + self.rum
    }
}

/// getDpkgPackages: packages whose current status is `installed`,
/// including `hold ok installed` (2.73).
fn dpkg_packages() -> u64 {
    util::read_file("/var/lib/dpkg/status")
        .map(|content| {
            content
                .lines()
                .filter(|line| line.starts_with("Status: ") && line.ends_with(" installed"))
                .count() as u64
        })
        .unwrap_or(0)
}

/// getNumAppImages: regular files/symlinks whose header carries the
/// AppImage magic (0x414901 or 0x414902 at offset 8), regardless of name.
fn count_appimages(dir: &str) -> u64 {
    use std::io::Read as _;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(meta) = std::fs::metadata(entry.path()) else { continue };
        if !meta.is_file() {
            continue;
        }
        let Ok(mut file) = std::fs::File::open(entry.path()) else { continue };
        let mut header = [0u8; 11];
        if file.read_exact(&mut header).is_err() {
            continue;
        }
        if header[..4] == [0x7F, b'E', b'L', b'F']
            && header[8] == b'A'
            && header[9] == b'I'
            && (header[10] == 1 || header[10] == 2)
        {
            count += 1;
        }
    }
    count
}

/// Simple fnmatch with FNM_PERIOD semantics for pacman Include globs.
fn glob_match(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    fn rec(p: &[char], n: &[char]) -> bool {
        let Some(&first) = p.first() else { return n.is_empty() };
        match first {
            '*' => (0..=n.len()).any(|i| rec(&p[1..], &n[i..])),
            '?' => !n.is_empty() && rec(&p[1..], &n[1..]),
            '[' => {
                if n.is_empty() {
                    return false;
                }
                let Some(close) = p[1..].iter().position(|&c| c == ']').map(|i| i + 1) else {
                    return first == n[0] && rec(&p[1..], &n[1..]);
                };
                let set = &p[1..close];
                let ch = n[0];
                let mut matched = false;
                let mut i = 0;
                while i < set.len() {
                    if i + 2 < set.len() && set[i + 1] == '-' {
                        if set[i] <= ch && ch <= set[i + 2] {
                            matched = true;
                        }
                        i += 3;
                    } else {
                        if set[i] == ch {
                            matched = true;
                        }
                        i += 1;
                    }
                }
                matched && rec(&p[close + 1..], &n[1..])
            },
            '\\' if p.len() > 1 => !n.is_empty() && n[0] == p[1] && rec(&p[2..], &n[1..]),
            c => !n.is_empty() && n[0] == c && rec(&p[1..], &n[1..]),
        }
    }
    // FNM_PERIOD: a leading wildcard does not match a leading dot.
    if n.first() == Some(&'.') && matches!(p.first(), Some('*' | '?' | '[')) {
        return false;
    }
    rec(&p, &n)
}

struct PacmanConfig {
    base_dir: String,
    db_path: Option<String>,
    root_dir: Option<String>,
    in_options: bool,
}

fn read_pacman_include(config: &mut PacmanConfig, value: &str, depth: u32) -> bool {
    let path = if value.starts_with('/') {
        format!("{}{}", config.base_dir, value)
    } else {
        value.to_string()
    };
    let pattern = value.rsplit('/').next().unwrap_or(value);
    if !pattern.contains(['*', '?', '[', '\\']) {
        return read_pacman_config(config, &path, depth);
    }
    let prefix_len = path.len() - pattern.len();
    let dir_path = &path[..prefix_len];
    let dir = if dir_path.is_empty() { "." } else { dir_path };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    let mut matches: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            glob_match(pattern, &name).then(|| format!("{dir_path}{name}"))
        })
        .collect();
    matches.sort();
    let mut keep_reading = true;
    for path in matches {
        if keep_reading {
            keep_reading = read_pacman_config(config, &path, depth);
        }
    }
    keep_reading
}

/// pacman config walk: Includes inherit the current section and may change
/// it for subsequent lines. Returns false once DBPath is found / depth limit hit.
fn read_pacman_config(config: &mut PacmanConfig, filename: &str, depth: u32) -> bool {
    let Ok(content) = std::fs::read_to_string(filename) else {
        return true;
    };
    for raw_line in content.lines() {
        let line = raw_line.trim_end();
        let key = line.trim_start_matches([' ', '\t']);
        if key.starts_with('[') {
            config.in_options = key == "[options]";
            continue;
        }
        if key.starts_with('#') {
            continue;
        }
        let Some(eq_pos) = key.find([' ', '\t', '=']) else { continue };
        let key_name = &key[..eq_pos];
        let mut value = key[eq_pos..].trim_start_matches([' ', '\t']);
        let Some(stripped) = value.strip_prefix('=') else { continue };
        value = stripped.trim_start_matches([' ', '\t']);
        if value.is_empty() {
            continue;
        }
        if key_name == "Include" {
            if depth == 10 {
                return false;
            }
            if !read_pacman_include(config, value, depth + 1) {
                return false;
            }
            continue;
        }
        if !config.in_options {
            continue;
        }
        if key_name == "DBPath" {
            config.db_path = Some(value.to_string());
            return false;
        }
        if key_name == "RootDir" && config.root_dir.is_none() {
            config.root_dir = Some(value.to_string());
        }
    }
    true
}

fn pacman_packages() -> u64 {
    let mut config = PacmanConfig {
        base_dir: "/".to_string(),
        db_path: None,
        root_dir: None,
        in_options: false,
    };
    read_pacman_config(&mut config, "/etc/pacman.conf", 0);
    if let Some(db_path) = config.db_path {
        let mut path = db_path;
        if !path.ends_with('/') {
            path.push('/');
        }
        path.push_str("local");
        return count_subdirs(&path);
    }
    let mut path = config.root_dir.unwrap_or_else(|| "/".to_string());
    if !path.ends_with('/') {
        path.push('/');
    }
    path.push_str("var/lib/pacman/local");
    count_subdirs(&path)
}

fn detect(timeout_ms: i32) -> PackagesResult {
    let mut counts = PackagesResult {
        dpkg: dpkg_packages(),
        flatpak_system: flatpak_app_packages("/var/lib/flatpak")
            + flatpak_runtime_packages("/var/lib/flatpak"),
        flatpak_user: std::env::var("HOME")
            .map(|home| {
                flatpak_app_packages(&format!("{home}/.local/share/flatpak"))
                    + flatpak_runtime_packages(&format!("{home}/.local/share/flatpak"))
            })
            .unwrap_or(0),
        pacman: pacman_packages(),
        apk: count_prefixed_lines("/lib/apk/db/installed", "P:"),
        appimage: std::env::var("HOME")
            .map(|home| count_appimages(&format!("{home}/AppImages")) + count_appimages(&format!("{home}/Applications")))
            .unwrap_or(0),
        emerge: count_nested_dirs("/var/db/pkg"),
        snap: count_files_with_ext("/var/lib/snapd/snaps", "snap"),
        tce: count_regular_files("/usr/local/tce.installed"),
        nix_default: nix_packages(timeout_ms, "/nix/var/nix/profiles/default"),
        nix_system: nix_packages(timeout_ms, "/run/current-system"),
        nix_user: nix_user_packages(timeout_ms),
        rpm: sqlite::query_int(
            "/var/lib/rpm/rpmdb.sqlite",
            "SELECT count(*) FROM Name WHERE key != 'gpg-pubkey'",
        ) as u64,
        rum: sqlite::query_int(
            "/var/lib/rakuos/rum-rpmdb/rpmdb.sqlite",
            "SELECT count(*) FROM Name WHERE key != 'gpg-pubkey'",
        ) as u64,
        pacman_branch: String::new(),
    };
    // Manjaro reports its update branch from pacman-mirrors.conf; the file
    // existing without a Branch line means the default branch.
    if let Some(content) = util::read_file("/etc/pacman-mirrors.conf") {
        counts.pacman_branch = content
            .lines()
            .find_map(|line| {
                let (key, value) = line.split_once('=')?;
                (key.trim() == "Branch").then(|| value.trim().to_string())
            })
            .unwrap_or_else(|| "stable".to_string());
    }
    counts
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let counts = detect(instance.processing_timeout);
    let mut any = false;
    let mut parts = Vec::new();

    let mut add = |count: u64, label: &str| {
        if count > 0 {
            any = true;
            parts.push(format!("{count} ({label})"));
        }
    };

    // managers in fastfetch's alphabetical print order
    add(counts.appimage, "appimage");
    add(counts.apk, "apk");
    add(counts.dpkg, "dpkg");
    add(counts.emerge, "portage");

    if counts.flatpak_user > 0 {
        add(counts.flatpak_system, "flatpak-system");
        add(counts.flatpak_user, "flatpak-user");
    } else {
        add(counts.flatpak_system, "flatpak");
    }

    add(counts.nix_system, "nix-system");
    add(counts.nix_user, "nix-user");
    add(counts.nix_default, "nix-default");
    add(counts.pacman, "pacman");
    add(counts.rpm, "rpm");
    add(counts.rum, "rum");
    add(counts.snap, "snap");
    add(counts.tce, "tce");

    if !any && crate::modules::entry_format(instance.entry).is_none() {
        return Vec::new();
    }
    if let Some(format) = crate::modules::entry_format(instance.entry) {
        let owned: Vec<String> = [
            ("am-system", 0), ("am-user", 0), ("appimage", counts.appimage), ("apk", counts.apk),
            ("brew", 0), ("brew-cask", 0), ("cards", 0), ("choco", 0), ("crux", 0),
            ("dpkg", counts.dpkg), ("emerge", counts.emerge), ("eopkg", 0),
            ("flatpak-system", counts.flatpak_system), ("flatpak-user", counts.flatpak_user),
            ("guix-home", 0), ("guix-system", 0), ("guix-user", 0), ("hpkg-system", 0),
            ("hpkg-user", 0), ("install-release", 0), ("kiss", 0), ("linglong", 0),
            ("lpkg", 0), ("lpkgbuild", 0), ("macports", 0), ("mport", 0), ("moss", 0),
            ("nix-default", counts.nix_default), ("nix-system", counts.nix_system), ("nix-user", counts.nix_user), ("opkg", 0),
            ("pacman", counts.pacman), ("pacstall", 0), ("paludis", 0), ("pisi", 0),
            ("pkg", 0), ("pkgsrc", 0), ("pkgtool", 0), ("porg", 0), ("rpm", counts.rpm), ("rum", counts.rum),
            ("scoop-global", 0), ("scoop-user", 0), ("snap", counts.snap), ("soar", 0),
            ("sorcery", 0), ("tce", counts.tce), ("winget", 0), ("xbps", 0),
            ("brew-all", 0), ("flatpak-all", counts.flatpak_system + counts.flatpak_user),
            ("guix-all", 0), ("hpkg-all", 0), ("nix-all", counts.nix_default + counts.nix_system + counts.nix_user), ("all", counts.all()),
        ]
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
        let mut args: Vec<crate::format_args::FormatArg> = owned
            .iter()
            .map(|item| {
                let (name, value) = item.split_once('=').unwrap_or(("", ""));
                crate::format_args::FormatArg {
                    name: match name {
                        "am-system" => "am-system",
                        "am-user" => "am-user",
                        "appimage" => "appimage",
                        "apk" => "apk",
                        "brew" => "brew",
                        "brew-cask" => "brew-cask",
                        "cards" => "cards",
                        "choco" => "choco",
                        "crux" => "crux",
                        "dpkg" => "dpkg",
                        "emerge" => "emerge",
                        "eopkg" => "eopkg",
                        "flatpak-system" => "flatpak-system",
                        "flatpak-user" => "flatpak-user",
                        "guix-home" => "guix-home",
                        "guix-system" => "guix-system",
                        "guix-user" => "guix-user",
                        "hpkg-system" => "hpkg-system",
                        "hpkg-user" => "hpkg-user",
                        "install-release" => "install-release",
                        "kiss" => "kiss",
                        "linglong" => "linglong",
                        "lpkg" => "lpkg",
                        "lpkgbuild" => "lpkgbuild",
                        "macports" => "macports",
                        "mport" => "mport",
                        "moss" => "moss",
                        "nix-default" => "nix-default",
                        "nix-system" => "nix-system",
                        "nix-user" => "nix-user",
                        "opkg" => "opkg",
                        "pacman" => "pacman",
                        "pacstall" => "pacstall",
                        "paludis" => "paludis",
                        "pisi" => "pisi",
                        "pkg" => "pkg",
                        "pkgsrc" => "pkgsrc",
                        "pkgtool" => "pkgtool",
                        "porg" => "porg",
                        "rpm" => "rpm",
                        "rum" => "rum",
                        "scoop-global" => "scoop-global",
                        "scoop-user" => "scoop-user",
                        "snap" => "snap",
                        "soar" => "soar",
                        "sorcery" => "sorcery",
                        "tce" => "tce",
                        "winget" => "winget",
                        "xbps" => "xbps",
                        "brew-all" => "brew-all",
                        "flatpak-all" => "flatpak-all",
                        "guix-all" => "guix-all",
                        "hpkg-all" => "hpkg-all",
                        "nix-all" => "nix-all",
                        "all" => "all",
                        _ => "",
                    },
                    value: crate::format_args::ArgValue::Str(value),
                }
            })
            .collect();
        args.push(crate::format_args::FormatArg {
            name: "pacman-branch",
            value: crate::format_args::ArgValue::Str(&counts.pacman_branch),
        });
        let rendered = crate::format_args::parse_format_string(
            format, &args, args.len() as u32, &crate::format_args::EngineEnv::new(instance));
        return vec![Row::new(instance.display_name("packages"), rendered)];
    }
    if !any {
        return Vec::new();
    }
    vec![Row::new(instance.display_name("packages"), parts.join(", "))]
}

/// ffGeneratePackagesJsonResult: `all` plus each nonzero manager count,
/// alphabetical, plus pacmanBranch when set.
pub fn json(instance: &Instance) -> JsonOutcome {
    let counts = detect(instance.processing_timeout);
    let mut result = Json::obj();
    result.push("all", counts.all());
    let entries = [
        ("apk", counts.apk),
        ("appimage", counts.appimage),
        ("dpkg", counts.dpkg),
        ("emerge", counts.emerge),
        ("flatpakSystem", counts.flatpak_system),
        ("flatpakUser", counts.flatpak_user),
        ("nixDefault", counts.nix_default),
        ("nixSystem", counts.nix_system),
        ("nixUser", counts.nix_user),
        ("pacman", counts.pacman),
        ("rpm", counts.rpm),
        ("rum", counts.rum),
        ("snap", counts.snap),
        ("tce", counts.tce),
    ];
    for (name, count) in entries {
        if count > 0 {
            result.push(name, count);
        }
    }
    if !counts.pacman_branch.is_empty() {
        result.push("pacmanBranch", counts.pacman_branch);
    }
    JsonOutcome::Result(result)
}
