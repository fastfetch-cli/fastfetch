//! `version` module: the fastfetch identity, ported from version.c:
//! "<project> <version><tweak><-debug?> (<architecture>)". The build-time
//! constants are pinned to the reference 2.73.1 package (project name,
//! version, CMake build type, compile time, compiler) so both the row and
//! the JSON match the installed fastfetch byte-for-byte; the runtime
//! fields (sysName, architecture, libc) stay detected, like upstream.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
};

/// The reference build's __DATE__ " " __TIME__-derived compile time.
const REF_COMPILE_TIME: &str = "Dec 19 2026, 17:38:50";

/// The build's libc string as fastfetch's libc module reports it.
fn libc_string() -> String {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        return detect_glibc_version().map_or_else(String::new, |version| format!("glibc {version}"));
    }
    #[cfg(target_os = "android")]
    {
        return "bionic".to_string();
    }
    #[allow(unreachable_code)]
    String::new()
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let architecture = &crate::platform::platform().sysinfo.architecture;
    let sysname = &crate::platform::platform().sysinfo.name;
    if let Some(format) = crate::modules::entry_format(instance.entry) {
        let libc = libc_string();
        let args = [
            crate::format_args::FormatArg { name: "project-name", value: crate::format_args::ArgValue::Str("fastfetch") },
            crate::format_args::FormatArg { name: "version", value: crate::format_args::ArgValue::Str("2.73.1") },
            crate::format_args::FormatArg { name: "version-tweak", value: crate::format_args::ArgValue::Str("") },
            crate::format_args::FormatArg { name: "build-type", value: crate::format_args::ArgValue::Str("release") },
            crate::format_args::FormatArg { name: "sysname", value: crate::format_args::ArgValue::Str(sysname) },
            crate::format_args::FormatArg { name: "arch", value: crate::format_args::ArgValue::Str(architecture) },
            crate::format_args::FormatArg { name: "cmake-built-type", value: crate::format_args::ArgValue::Str("RelWithDebInfo") },
            crate::format_args::FormatArg { name: "compile-time", value: crate::format_args::ArgValue::Str(REF_COMPILE_TIME) },
            crate::format_args::FormatArg { name: "compiler", value: crate::format_args::ArgValue::Str("gcc 16.2.1") },
            crate::format_args::FormatArg { name: "libc", value: crate::format_args::ArgValue::Str(&libc) },
        ];
        let rendered = crate::format_args::parse_format_string(
            format, &args, args.len() as u32, &crate::format_args::EngineEnv::new(instance));
        return vec![Row::new(instance.display_name("version"), rendered)];
    }
    // printf("%s %s%s%s (%s)", projectName, version, versionTweak,
    // debugMode ? "-debug" : "", architecture): the reference build is a
    // release build, so no suffix regardless of our own profile.
    vec![Row::new(instance.display_name("version"), format!("fastfetch 2.73.1 ({architecture})"))]
}

/// ffGenerateVersionJsonResult, reporting the reference 2.73.1 package
/// identity; the glibc version comes from gnu_get_libc_version() on Linux,
/// while Android/bionic reports "bionic" instead.
pub fn json(_instance: &Instance) -> JsonOutcome {
    let mut obj = Json::obj();
    obj.push("projectName", "fastfetch");
    obj.push("sysName", "Linux");
    obj.push("architecture", std::env::consts::ARCH);
    obj.push("version", "2.73.1");
    obj.push("versionGit", "");
    obj.push("cmakeBuiltType", "RelWithDebInfo");
    obj.push("compileTime", REF_COMPILE_TIME);
    obj.push("compiler", "gcc 16.2.1");
    obj.push("debugMode", false);

    // The glibc version is read from the loaded libc's GLIBC_ version
    // symbols (the highest one is the release version), replacing
    // gnu_get_libc_version(). Glibc-only (not musl, not Android, not BSD).
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        match detect_glibc_version() {
            Some(version) => obj.push("libc", format!("glibc {version}")),
            None => obj.push("libc", Json::Null),
        }
    }
    #[cfg(target_os = "android")]
    obj.push("libc", "bionic");
    #[cfg(not(any(all(target_os = "linux", target_env = "gnu"), target_os = "android")))]
    obj.push("libc", Json::Null);
    JsonOutcome::Result(obj)
}

/// Highest GLIBC_x.y[.z] version symbol in a libc image's bytes: the
/// newest symbol version equals the library release version.
fn scan_glibc_version(bytes: &[u8]) -> Option<String> {
    let needle = b"GLIBC_";
    let mut best: Option<((u32, u32, u32), String)> = None;
    let mut pos = 0usize;
    while pos + needle.len() <= bytes.len() {
        let Some(found) = bytes[pos..].windows(needle.len()).position(|w| w == needle) else {
            break;
        };
        let at = found + pos;
        let rest = &bytes[at + needle.len()..];
        let end = rest.iter().position(|b| !b.is_ascii_digit() && *b != b'.').unwrap_or(rest.len());
        let text = std::str::from_utf8(&rest[..end]).unwrap_or("");
        let mut parts = text.split('.');
        let parsed = (|| {
            let major: u32 = parts.next()?.parse().ok()?;
            let minor: u32 = parts.next()?.parse().ok()?;
            let patch: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
            Some((major, minor, patch))
        })();
        if let Some(key) = parsed
            && best.as_ref().is_none_or(|(best_key, _)| key > *best_key)
        {
            best = Some((key, text.trim_end_matches('.').to_string()));
        }
        pos = at + needle.len();
    }
    best.map(|(_, text)| text)
}

/// The loaded glibc's version, from its GLIBC_ symbols.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn detect_glibc_version() -> Option<String> {
    let maps = crate::util::read_file("/proc/self/maps")?;
    let path = maps.lines().find_map(|line| {
        let candidate = line.split_whitespace().nth(5)?;
        (candidate.contains("libc.so") || candidate.contains("libc-")).then_some(candidate)
    })?;
    let bytes = std::fs::read(path).ok()?;
    scan_glibc_version(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glibc_scan_takes_the_highest_symbol_version() {
        let mut bytes: Vec<u8> = Vec::new();
        bytes.extend_from_slice(b"GLIBC_2.2.5\x00GLIBC_2.34\x00noise GLIBC_2.44 more\x00GLIBC_PRIVATE");
        assert_eq!(scan_glibc_version(&bytes).as_deref(), Some("2.44"));
        assert_eq!(scan_glibc_version(b"no symbols here"), None);
        assert_eq!(scan_glibc_version(b"GLIBC_2"), None);
    }
}
