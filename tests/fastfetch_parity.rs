#![forbid(unsafe_code)]

#![cfg(target_os = "linux")]
//! Byte-for-byte output parity against the reference fastfetch 2.73.1.
//!
//! The comparison is possible only on Linux and only when the exact reference
//! version is available. Set `FASTFETCH_FASTFETCH` to the binary path, or place
//! it at `/usr/sbin/fastfetch` or `/usr/bin/fastfetch`. When no matching
//! reference is found the tests report a skip and pass: native ports and
//! systems with a different fastfetch version must not fail for that reason.
//!
//! Every case runs both binaries with the same arguments and environment,
//! with `NO_CONFIG=1`. The
//! cases cover all built-in distro logos, a matrix of terminal/locale/session
//! environments, terminal-emulator env fallbacks, shell env and real
//! shell launchers, COLUMNS/LINES env, raw PTY output across many
//! terminal sizes, and distro identities (from os-release fixtures in
//! a mount namespace) across pipe, JSON and small-logo modes.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const REFERENCE_VERSION: &str = "2.73.1";
const BIN: &str = env!("CARGO_BIN_EXE_fastfetch");

struct Reference {
    path: PathBuf,
}

/// Locate a fastfetch binary whose `--version-raw` is exactly 2.73.1.
fn reference() -> Option<&'static Reference> {
    static FOUND: OnceLock<Option<Reference>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let mut candidates = Vec::new();
            if let Some(path) = std::env::var_os("FASTFETCH_FASTFETCH") {
                // An explicit path is authoritative; never silently fall back
                // to a different (possibly mismatched) system fastfetch.
                candidates.push(PathBuf::from(path));
            } else {
                candidates.push(PathBuf::from("/usr/sbin/fastfetch"));
                candidates.push(PathBuf::from("/usr/bin/fastfetch"));
            }

            for path in candidates {
                let Ok(out) = Command::new(&path)
                    .arg("--version-raw")
                    .env("NO_CONFIG", "1")
                    .output()
                else {
                    continue;
                };
                if out.status.success()
                    && String::from_utf8_lossy(&out.stdout).trim() == REFERENCE_VERSION
                {
                    return Some(Reference { path });
                }
            }
            None
        })
        .as_ref()
}

/// Whether the reference binary was built with a given --list-features entry.
fn reference_has_feature(reference: &Reference, feature: &str) -> bool {
    Command::new(&reference.path)
        .args(["--list-features", "--pipe"])
        .env("NO_CONFIG", "1")
        .output()
        .ok()
        .is_some_and(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .any(|line| line.trim().eq_ignore_ascii_case(feature))
        })
}

/// Whether the reference binary includes post-2.73.1 dev changes.
fn reference_is_dev(reference: &Reference) -> bool {
    Command::new(&reference.path)
        .args(["--help"])
        .env("NO_CONFIG", "1")
        .output()
        .ok()
        .is_some_and(|out| String::from_utf8_lossy(&out.stdout).contains("--kitty-stream"))
}

macro_rules! reference_or_skip {
    () => {
        match reference() {
            Some(reference) => reference,
            None => {
                eprintln!(
                    "skipping fastfetch 2.73.1 parity test; set FASTFETCH_FASTFETCH to a \
                     matching binary to enable it"
                );
                return;
            }
        }
    };
}

type Captured = (Vec<u8>, Vec<u8>, Option<i32>);

fn capture(bin: &Path, _parity: bool, args: &[&str], scenario: &[(&str, &str)]) -> Captured {
    let mut command = Command::new(bin);
    command
        .args(args)
        .env("NO_CONFIG", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in scenario {
        command.env(key, value);
    }
    let out = command.output().unwrap_or_else(|err| panic!("spawn {bin:?} failed: {err}"));
    (out.stdout, out.stderr, out.status.code())
}

fn preview(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(400)]);
    format!("{text:?}")
}

/// X11 authorization warnings come from the host display server, not the
/// program under test; strip them when they contaminate one side's stderr.
fn normalized_stderr(bytes: &[u8]) -> Vec<u8> {
    const WARNING: &str = "Authorization required, but no authorization protocol specified";
    let text = String::from_utf8_lossy(bytes);
    if !text.contains(WARNING) {
        return bytes.to_vec();
    }
    text.lines()
        .filter(|line| *line != WARNING && !line.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .into_bytes()
}

fn assert_captured(upstream: Captured, local: Captured, context: &str) {
    assert_eq!(upstream.2, local.2, "exit status differs: {context}");
    assert_eq!(
        normalized_stderr(&upstream.1),
        normalized_stderr(&local.1),
        "stderr differs: {context}\nfastfetch: {}\nfastfetch: {}",
        preview(&upstream.1),
        preview(&local.1)
    );
    assert_eq!(
        upstream.0, local.0,
        "stdout differs: {context}\nfastfetch: {}\nfastfetch: {}",
        preview(&upstream.0),
        preview(&local.0)
    );
}

fn assert_pair(reference: &Reference, args: &[&str], scenario: &[(&str, &str)]) {
    let upstream = capture(&reference.path, false, args, scenario);
    let local = capture(Path::new(BIN), true, args, scenario);
    assert_captured(upstream, local, &format!("args={args:?} scenario={scenario:?}"));
}

/// First quoted alias on each `--list-logos` line, e.g. `"Amazon Linux" "amzn"`
/// yields `Amazon Linux`. Both binaries list the same 547 entries.
fn builtin_logo_names(reference: &Reference) -> Vec<String> {
    let out = Command::new(&reference.path)
        .args(["--list-logos", "--pipe"])
        .env("NO_CONFIG", "1")
        .output()
        .unwrap_or_else(|err| panic!("fastfetch --list-logos failed: {err}"));
    assert!(out.status.success(), "fastfetch --list-logos exited badly");
    let mut names = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some((_, rest)) = line.split_once(')') else {
            continue;
        };
        let Some(start) = rest.find('"') else {
            continue;
        };
        let tail = &rest[start + 1..];
        let Some(end) = tail.find('"') else {
            continue;
        };
        names.push(tail[..end].to_owned());
    }
    assert!(names.len() > 500, "only {} logos listed", names.len());
    names
}

#[test]
fn every_builtin_distro_logo_matches_in_pipe_mode() {
    let reference = reference_or_skip!();
    let dev = reference_is_dev(reference);
    for logo in builtin_logo_names(reference) {
        if !dev && logo.eq_ignore_ascii_case("Oreon") {
            continue;
        }
        assert_pair(reference, &["--pipe", "--structure", "Separator", "--logo", &logo], &[]);
    }
}

const ENVIRONMENTS: &[&[(&str, &str)]] = &[
    &[],
    &[("LC_ALL", "C"), ("LANG", "C")],
    &[("LC_ALL", "C.UTF-8"), ("LANG", "C.UTF-8")],
    &[("TERM", "xterm-256color"), ("COLORTERM", "truecolor")],
    &[("TERM", "xterm-256color"), ("NO_COLOR", "1")],
    &[("TERM", "dumb")],
    &[("TZ", "Pacific/Kiritimati")],
    &[("SSH_CONNECTION", "10.0.0.1 1234 10.0.0.2 22"), ("SSH_TTY", "/dev/pts/3")],
    &[("CI", "true"), ("GITHUB_ACTIONS", "true")],
    &[
        ("XDG_SESSION_TYPE", "wayland"),
        ("XDG_CURRENT_DESKTOP", "GNOME"),
        ("WAYLAND_DISPLAY", "wayland-0"),
    ],
    &[("XDG_CURRENT_DESKTOP", "GNOME"), ("DESKTOP_SESSION", "gnome")],
    &[("SHELL", "/bin/zsh")],
    &[("COLUMNS", "30")],
    &[("COLUMNS", "200"), ("LINES", "10")],
    &[("TERM_PROGRAM", "kitty"), ("TERM_PROGRAM_VERSION", "0.30.0")],
    &[("TERM_PROGRAM", "ghostty"), ("TERM", "xterm-ghostty")],
    &[("LC_ALL", "en_US.UTF-8"), ("LANG", "en_US.UTF-8")],
    &[("LC_ALL", "ja_JP.UTF-8"), ("LANG", "ja_JP.UTF-8")],
];

#[test]
fn environment_matrix_matches_in_pipe_and_json_modes() {
    let reference = reference_or_skip!();
    for scenario in ENVIRONMENTS {
        assert_pair(reference, &["--pipe", "--structure", "Separator", "--logo", "arch"], scenario);
        assert_pair(
            reference,
            &["--format", "json", "--structure", "Separator", "--logo", "arch"],
            scenario,
        );
    }
}

/// Terminal-emulator identification is env-driven once no terminal
/// process is found in the ancestor walk (TERM_PROGRAM, LC_TERMINAL,
/// kitty/windows-terminal/alacritty pid-or-presence vars, TERM values),
/// so sweep those inputs against the reference in both output modes.
const TERMINAL_ENVIRONMENTS: &[&[(&str, &str)]] = &[
    &[("TERM", "xterm")],
    &[("TERM", "xterm-256color")],
    &[("TERM", "screen-256color")],
    &[("TERM", "tmux-256color")],
    &[("TERM", "rxvt-unicode-256color")],
    &[("TERM", "st-256color")],
    &[("TERM", "linux")],
    &[("TERM", "vt100")],
    &[("TERM", "dumb")],
    &[("TERM", "xterm-kitty")],
    &[("TERM", "xterm-ghostty")],
    &[("TERM", "alacritty")],
    &[("TERM", "wezterm")],
    &[("TERM", "foot")],
    &[("TERM", "contour")],
    &[("TERM", "unknown-term-xyz")],
    &[("TERM_PROGRAM", "kitty"), ("TERM_PROGRAM_VERSION", "0.30.0")],
    &[("TERM_PROGRAM", "alacritty"), ("TERM_PROGRAM_VERSION", "0.13.2")],
    &[("TERM_PROGRAM", "ghostty"), ("TERM_PROGRAM_VERSION", "1.2.0")],
    &[("TERM_PROGRAM", "wezterm"), ("TERM_PROGRAM_VERSION", "20240203")],
    &[("TERM_PROGRAM", "iTerm.app"), ("TERM_PROGRAM_VERSION", "3.5.0")],
    &[("TERM_PROGRAM", "Apple_Terminal"), ("TERM_PROGRAM_VERSION", "454")],
    &[("TERM_PROGRAM", "vscode"), ("TERM_PROGRAM_VERSION", "1.85.0")],
    &[("TERM_PROGRAM", "WarpTerminal"), ("TERM_PROGRAM_VERSION", "0.2024.1")],
    &[("TERM_PROGRAM", "tmux"), ("TERM_PROGRAM_VERSION", "3.4")],
    &[("TERM_PROGRAM", "contour"), ("TERM_PROGRAM_VERSION", "0.4.0")],
    &[("TERM_PROGRAM", "foot"), ("TERM_PROGRAM_VERSION", "1.16.0")],
    &[("LC_TERMINAL", "iTerm2"), ("LC_TERMINAL_VERSION", "3.5.0")],
    &[("KITTY_INSTALLATION_DIR", "/usr/lib/kitty")],
    &[("KITTY_PID", "4194303")],
    &[("WT_SESSION", "{00000000-0000-0000-0000-000000000000}")],
    &[("WT_PROFILE_ID", "{00000000-0000-0000-0000-000000000000}")],
    &[("ConEmuPID", "4194303")],
    &[("ALACRITTY_SOCKET", "/tmp/alacritty.sock")],
    &[("ALACRITTY_LOG", "/tmp/alacritty.log")],
    &[("ALACRITTY_WINDOW_ID", "0x1")],
    &[("KONSOLE_VERSION", "231200")],
    &[("GNOME_TERMINAL_SCREEN", "/org/gnome/Terminal/screen/0")],
    &[("GNOME_TERMINAL_SERVICE", ":1.42")],
    &[("SSH_TTY", "/dev/pts/99")],
];

#[test]
fn terminal_emulator_environments_match() {
    let reference = reference_or_skip!();
    for scenario in TERMINAL_ENVIRONMENTS {
        assert_pair(
            reference,
            &["--pipe", "--structure", "Terminal", "--logo", "none"],
            scenario,
        );
        assert_pair(
            reference,
            &["--format", "json", "--structure", "Terminal", "--logo", "none"],
            scenario,
        );
    }
}

/// The `SHELL` env fallback and per-shell version dispatch inputs
/// (including the pwsh-preview spelling upstream 2.72 added).
const SHELL_ENVIRONMENTS: &[&[(&str, &str)]] = &[
    &[("SHELL", "/bin/bash")],
    &[("SHELL", "/bin/zsh")],
    &[("SHELL", "/usr/bin/fish")],
    &[("SHELL", "/bin/sh")],
    &[("SHELL", "/usr/bin/dash")],
    &[("SHELL", "/usr/bin/ksh")],
    &[("SHELL", "/usr/bin/nu")],
    &[("SHELL", "/usr/bin/xonsh")],
    &[("SHELL", "/usr/bin/pwsh")],
    &[("SHELL", "/usr/bin/pwsh-preview")],
    &[("SHELL", "/usr/bin/pwsh"), ("POWERSHELL_VERSION", "7.4.6")],
    &[("SHELL", "/bin/bash"), ("FFTS_IGNORE_PARENT", "1")],
];

#[test]
fn shell_environments_match() {
    let reference = reference_or_skip!();
    for scenario in SHELL_ENVIRONMENTS {
        assert_pair(
            reference,
            &["--format", "json", "--structure", "Shell", "--logo", "none"],
            scenario,
        );
        assert_pair(
            reference,
            &["--pipe", "--structure", "Shell", "--logo", "none"],
            scenario,
        );
    }
}

/// COLUMNS/LINES env influence width-sensitive rendering even when
/// stdout is not a terminal; sweep them in pipe mode.
#[test]
fn columns_env_matches_in_pipe_mode() {
    let reference = reference_or_skip!();
    for scenario in [
        &[("COLUMNS", "1")][..],
        &[("COLUMNS", "30")][..],
        &[("COLUMNS", "40")][..],
        &[("COLUMNS", "80")][..],
        &[("COLUMNS", "200")][..],
        &[("COLUMNS", "500")][..],
        &[("COLUMNS", "80"), ("LINES", "5")][..],
        &[("COLUMNS", "40"), ("LINES", "100")][..],
    ] {
        assert_pair(
            reference,
            &["--pipe", "--structure", "Separator", "--logo", "arch"],
            scenario,
        );
        assert_pair(
            reference,
            &["--pipe", "--structure", "OS"],
            scenario,
        );
    }
}

/// Run a binary from inside a concrete shell process (both binaries
/// see the same ancestor chain), or None when the shell is not
/// installed. The shell is not exec'd away, so it stays the parent
/// the shell/terminal ancestor walks start from.
fn capture_via_shell(
    shell: &str,
    script: &str,
    bin: &Path,
    _parity: bool,
    scenario: &[(&str, &str)],
) -> Option<Captured> {
    let mut command = Command::new(shell);
    command
        .args(["-c", script])
        .env("NO_CONFIG", "1")
        .env("FF_BIN", bin)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in scenario {
        command.env(key, value);
    }
    match command.output() {
        Ok(out) => Some((out.stdout, out.stderr, out.status.code())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => panic!("spawn {shell} failed: {err}"),
    }
}

#[test]
fn shell_launchers_match() {
    let reference = reference_or_skip!();
    // POSIX shells share one -c script shape; fish expands $FF_BIN
    // unquoted (its command-position variable expansion). Pipe mode
    // on purpose: when the detected shell is the launcher itself its
    // pid/ppid/exePath differ between the two sequential runs, while
    // the pipe rows (pretty names and versions) must not.
    const POSIX_SCRIPT: &str = "\"$FF_BIN\" --pipe --structure Shell:Terminal --logo none";
    const FISH_SCRIPT: &str = "$FF_BIN --pipe --structure Shell:Terminal --logo none";
    let shells: &[(&str, &str)] = &[
        ("sh", POSIX_SCRIPT),
        ("bash", POSIX_SCRIPT),
        ("zsh", POSIX_SCRIPT),
        ("dash", POSIX_SCRIPT),
        ("ksh", POSIX_SCRIPT),
        ("mksh", POSIX_SCRIPT),
        ("fish", FISH_SCRIPT),
    ];
    let mut ran = 0;
    for (shell, script) in shells {
        for scenario in [&[][..], &[("FFTS_IGNORE_PARENT", "1")][..]] {
            let upstream = capture_via_shell(shell, script, &reference.path, false, scenario);
            let Some(upstream) = upstream else {
                continue; // shell not installed; nothing to compare
            };
            ran += 1;
            let local = capture_via_shell(shell, script, Path::new(BIN), true, scenario)
                .unwrap_or_else(|| panic!("fastfetch binary missing under {shell}"));
            assert_captured(upstream, local, &format!("launcher={shell} scenario={scenario:?}"));
        }
    }
    assert!(ran > 0, "no shells found to launch parity binaries from");
}

#[test]
fn custom_format_strings_match() {
    let reference = reference_or_skip!();
    let dir = std::env::temp_dir().join(format!("fastfetch-parity-format-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|err| panic!("mkdir failed: {err}"));
    let config = dir.join("config.jsonc");
    let mut config_text = r#"{"modules":[
            {"type":"os","format":"{sysname}|{name}|{pretty-name}|{id}|{id-like}|{variant}|{variant-id}|{version}|{version-id}|{codename}|{build-id}|{arch}|{kernel-release}"},
            {"type":"kernel","format":"{sysname}|{release}|{version}|{arch}|{page-size}"},
            {"type":"initsystem","format":"{name}|{exe}|{version}|{pid}"},
            {"type":"packages","format":"{dpkg}|{pacman}|{pacman-branch}|{flatpak-system}|{flatpak-user}|{appimage}|{all}"},
            {"type":"npu","format":"{name}|{frequency}|{core-count}"},
            {"type":"powerprofile","format":"{profile}|{platform-api}"},
            {"type":"brightness","format":"{percentage}|{name}|{max}|{min}|{current}|{percentage-bar}|{is-builtin}"},
            {"type":"camera","format":"{name}|{vendor}|{colorspace}|{id}|{width}|{height}"},
            {"type":"codec","format":"{gpu}|{direction}|{types}|{platform-api}"},
            {"type":"display","format":"{width}|{height}|{refresh-rate}|{scaled-width}|{scaled-height}|{name}|{type}|{rotation}|{is-primary}|{physical-width}|{physical-height}|{inch}|{ppi}|{bit-depth}|{hdr-enabled}|{manufacture-year}|{manufacture-week}|{serial}|{platform-api}|{hdr-compatible}|{scale-factor}|{preferred-width}|{preferred-height}|{preferred-refresh-rate}|{dpi}"},
            {"type":"cpu","format":"{name}|{vendor}|{cores-physical}|{cores-logical}|{cores-online}|{freq-base}|{freq-max}|{temperature}|{core-types}|{packages}|{march}|{numa-nodes}|{code-name}|{technology}"},
            {"type":"gpu","format":"{vendor}|{name}|{driver}|{temperature}|{core-count}|{type}|{dedicated-total}|{dedicated-used}|{shared-total}|{shared-used}|{platform-api}|{frequency}|{index}|{dedicated-percentage-num}|{dedicated-percentage-bar}|{shared-percentage-num}|{shared-percentage-bar}|{core-usage-num}|{core-usage-bar}|{memory-type}|{pcie-max-speed}|{pcie-curr-speed}"},
            {"type":"localip","format":"{ipv4}|{ipv6}|{mac}|{ifname}|{is-default-route}|{mtu}|{speed}|{flags}"},
            {"type":"physicalmemory","format":"{bytes}|{size}|{max-speed}|{running-speed}|{type}|{form-factor}|{locator}|{vendor}|{serial}|{part-number}|{is-ecc-enabled}|{is-installed}"},
            {"type":"monitor","format":"{name}|{width}|{height}|{physical-width}|{physical-height}|{inch}|{ppi}|{manufacture-year}|{manufacture-week}|{serial}|{refresh-rate}|{hdr-compatible}"},
            {"type":"cursor","format":"{theme}|{size}"},
            {"type":"opengl","format":"{version}|{renderer}|{vendor}|{slv}|{library}"},
            {"type":"vulkan","format":"{driver}|{api-version}|{conformance-version}|{instance-version}"},
            {"type":"bootmgr","format":"{name}|{firmware-path}|{firmware-name}|{secure-boot}|{order}"}
        ]}"#
        .to_string();
    if !reference_is_dev(reference) {
        config_text = config_text.replace(
            "{\"type\":\"localip\",\"format\":\"{ipv4}|{ipv6}|{mac}|{ifname}|{is-default-route}|{mtu}|{speed}|{flags}\"},",
            "",
        );
    }
    if !reference_has_feature(reference, "vulkan") {
        config_text = config_text.replace(
            "{\"type\":\"vulkan\",\"format\":\"{driver}|{api-version}|{conformance-version}|{instance-version}\"},",
            "",
        );
    }
    std::fs::write(&config, config_text)
        .unwrap_or_else(|err| panic!("write config failed: {err}"));
    let config_str = config.to_str().unwrap_or_else(|| panic!("config path is not UTF-8"));
    for mode in [&["--pipe"][..], &["--format", "json"][..]] {
        let args: Vec<&str> = ["-c", config_str, "--logo", "none"].into_iter().chain(mode.iter().copied()).collect();
        let upstream = capture(&reference.path, false, &args, &[]);
        let local = capture(Path::new(BIN), true, &args, &[]);
        assert_captured(upstream, local, &format!("custom formats {mode:?}"));
    }
    let _ = std::fs::remove_file(&config);
    let _ = std::fs::remove_dir(&dir);
}

#[test]
fn distro_logo_color_overrides_match_across_environments() {
    let reference = reference_or_skip!();
    for (logo, scenario) in [
        ("ubuntu", &[][..]),
        ("debian", &[("LC_ALL", "C"), ("LANG", "C")][..]),
        ("fedora", &[("TERM", "xterm-256color"), ("NO_COLOR", "1")][..]),
        ("alpine", &[("TERM", "xterm-256color"), ("COLORTERM", "truecolor")][..]),
    ] {
        assert_pair(
            reference,
            &[
                "--pipe",
                "--structure",
                "Separator",
                "--logo",
                logo,
                "--logo-color-1",
                "red",
                "--logo-color-2",
                "#00FF00",
            ],
            scenario,
        );
    }
}

#[cfg(unix)]
mod pty {
    use super::*;
    use std::time::{Duration, Instant};

    /// Open a PTY pair sized to (24, cols): (master, slave) files.
    fn open_pty_pair(cols: u16, rows: u16) -> (std::fs::File, std::fs::File) {
        let master_fd = rustix::pty::openpt(
            rustix::pty::OpenptFlags::RDWR | rustix::pty::OpenptFlags::NOCTTY,
        )
        .unwrap_or_else(|err| panic!("openpt failed: {err}"));
        rustix::pty::grantpt(&master_fd).unwrap_or_else(|err| panic!("grantpt failed: {err}"));
        rustix::pty::unlockpt(&master_fd).unwrap_or_else(|err| panic!("unlockpt failed: {err}"));
        let slave_name = rustix::pty::ptsname(&master_fd, Vec::new())
            .unwrap_or_else(|err| panic!("ptsname failed: {err}"));
        let master = std::fs::File::from(master_fd);
        rustix::termios::tcsetwinsize(
            &master,
            rustix::termios::Winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 },
        )
        .unwrap_or_else(|err| panic!("tcsetwinsize failed: {err}"));
        let slave_path = slave_name
            .to_str()
            .unwrap_or_else(|_| panic!("ptsname is not UTF-8"))
            .to_owned();
        let slave = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&slave_path)
            .unwrap_or_else(|err| panic!("open slave failed: {err}"));
        (master, slave)
    }

    /// One poll+read step: append available bytes; false means EOF.
    fn poll_read(master: &std::fs::File, out: &mut Vec<u8>) -> bool {
        use std::io::Read as _;
        let mut fds = [rustix::event::PollFd::new(master, rustix::event::PollFlags::IN)];
        let timeout = rustix::time::Timespec { tv_sec: 0, tv_nsec: 100_000_000 };
        if !rustix::event::poll(&mut fds, Some(&timeout)).is_ok_and(|n| n > 0) {
            return true; // not ready; caller checks its deadline/child
        }
        let mut buf = [0u8; 4096];
        let mut reader = master;
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => false,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                true
            },
        }
    }
    fn capture_pty(
        bin: &Path,
        _parity: bool,
        scenario: &[(&str, &str)],
        cols: u16,
        rows: u16,
        args: &[&str],
    ) -> (Vec<u8>, Option<i32>) {
        let (master, slave) = open_pty_pair(cols, rows);

        // The command (and its slave Stdio) drops at the end of this block,
        // closing the parent's slave fd so the master sees EOF once the
        // child exits; keeping it alive would hang the drain loop below.
        let mut child = {
            let mut command = Command::new(bin);
            command.args(args)
                .env("NO_CONFIG", "1")
                .env("TERM", "xterm-256color")
                .env_remove("NO_COLOR")
                .stdin(Stdio::null())
                .stderr(Stdio::null());
            for (key, value) in scenario {
                if *key == "TERM" || *key == "NO_COLOR" {
                    command.env(key, value);
                }
            }
            command
                .stdout(Stdio::from(slave))
                .spawn()
                .unwrap_or_else(|err| panic!("spawn under PTY failed: {err}"))
        };

        let mut out = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !poll_read(&master, &mut out) {
                break;
            }
            if child
                .try_wait()
                .unwrap_or_else(|err| panic!("try_wait on PTY child failed: {err}"))
                .is_some()
            {
                let drain_deadline = Instant::now() + Duration::from_secs(2);
                while Instant::now() < drain_deadline {
                    if !poll_read(&master, &mut out) {
                        break;
                    }
                }
                break;
            }
        }
        let status = child.wait().unwrap_or_else(|err| panic!("wait on PTY child failed: {err}"));
        // Some argument shapes legitimately exit nonzero in both
        // binaries (e.g. --small with a logo that has no small variant
        // exits 144 upstream and here); compare statuses, do not assert.
        (out, status.code())
    }

    #[test]
    fn pty_output_matches_at_multiple_widths_and_terminals() {
        let reference = reference_or_skip!();
        for cols in [20, 40, 80, 120, 200] {
            for scenario in [
                &[][..],
                &[("TERM", "dumb")][..],
                &[("NO_COLOR", "1")][..],
                &[("COLORTERM", "truecolor")][..],
            ] {
                let args = ["--structure", "Separator", "--logo", "arch"];
                let upstream = capture_pty(&reference.path, false, scenario, cols, 24, &args);
                let local = capture_pty(Path::new(BIN), true, scenario, cols, 24, &args);
                assert_eq!(
                    upstream, local,
                    "PTY output differs at {cols} columns with {scenario:?}\nfastfetch: {}\nfastfetch: {}",
                    preview(&upstream.0),
                    preview(&local.0)
                );
            }
        }
    }
    #[test]
    fn pty_output_matches_at_many_sizes() {
        let reference = reference_or_skip!();
        let sizes: &[(u16, u16)] = &[
            (1, 24), (5, 24), (10, 24), (15, 24), (25, 24), (30, 24), (45, 24),
            (50, 24), (60, 24), (70, 24), (90, 24), (100, 24), (110, 24), (140, 24),
            (160, 24), (180, 24), (240, 24), (300, 24),
            (30, 1), (30, 3), (30, 50), (80, 1), (80, 2), (80, 5), (80, 10),
            (80, 50), (80, 100),
        ];
        for &(cols, rows) in sizes {
            let args = ["--structure", "Separator", "--logo", "arch"];
            let upstream = capture_pty(&reference.path, false, &[], cols, rows, &args);
            let local = capture_pty(Path::new(BIN), true, &[], cols, rows, &args);
            assert_eq!(
                upstream, local,
                "PTY output differs at {cols}x{rows}
fastfetch: {}
fastfetch: {}",
                preview(&upstream.0),
                preview(&local.0)
            );
        }
        // Logo variants and a stable multi-module structure exercise
        // the top-vs-left logo position and small-logo thresholds.
        for (args, cols) in [
            (&["--structure", "Separator", "--logo", "arch", "--small"][..], 30),
            (&["--structure", "Separator", "--logo", "arch", "--small"][..], 80),
            (&["--structure", "Separator", "--logo", "ubuntu"][..], 45),
            (&["--structure", "Separator", "--logo", "ubuntu", "--small"][..], 45),
            (&["--structure", "OS:Kernel:Separator", "--logo", "none"][..], 60),
            (&["--structure", "OS:Kernel:Separator"][..], 25),
            (&["--structure", "OS:Kernel:Separator", "--logo-position", "top"][..], 200),
        ] {
            let upstream = capture_pty(&reference.path, false, &[], cols, 24, args);
            let local = capture_pty(Path::new(BIN), true, &[], cols, 24, args);
            assert_eq!(
                upstream, local,
                "PTY output differs for {args:?} at {cols} columns
fastfetch: {}
fastfetch: {}",
                preview(&upstream.0),
                preview(&local.0)
            );
        }
    }
}



#[test]
fn metadata_surfaces_match() {
    let reference = reference_or_skip!();
    const STATIC_ARGS: &[&[&str]] = &[
        &["--version"],
        &["--version-raw"],
        &["--list-modules", "--pipe"],
        &["--list-modules", "autocompletion"],
        &["--print-structure"],
        &["-h", "logo"],
    ];
    for args in STATIC_ARGS {
        assert_pair(reference, args, &[]);
    }
    if reference_is_dev(reference) {
        assert_pair(reference, &["--help"], &[]);
        assert_pair(reference, &["--help-raw"], &[]);
        assert_pair(reference, &["--list-logos", "--pipe"], &[]);
        assert_pair(reference, &["-h", "format-json"], &[]);
        assert_pair(reference, &["-h", "disable-linewrap"], &[]);
        assert_pair(reference, &["-h", "fraction-ndigits"], &[]);
    }
    // Every module's `-h <module>-format` table comes from the same
    // generated format-args data as the reference.
    let out = Command::new(&reference.path)
        .args(["--list-modules", "--pipe"])
        .env("NO_CONFIG", "1")
        .output()
        .unwrap_or_else(|err| panic!("fastfetch --list-modules failed: {err}"));
    assert!(out.status.success());
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some(head) = line.split(':').next() else { continue };
        let Some(name) = head.split(')').nth(1).and_then(|rest| rest.split_whitespace().last()) else {
            continue;
        };
        let flag = format!("{}-format", name.to_ascii_lowercase());
        if !reference_is_dev(reference)
            && matches!(flag.as_str(), "localip-format" | "packages-format")
        {
            continue;
        }
        assert_pair(reference, &["-h", &flag], &[]);
    }
}

#[test]
fn new_2731_modules_match() {
    let reference = reference_or_skip!();
    for module in ["NPU", "PowerProfile"] {
        assert_pair(reference, &["--pipe", "--structure", module, "--logo", "none"], &[]);
        assert_pair(
            reference,
            &["--format", "json", "--structure", module, "--logo", "none"],
            &[],
        );
        assert_pair(
            reference,
            &["--format", "json", "--structure", module, "--logo", "none", "--show-errors", "true"],
            &[],
        );
    }
}

#[test]
fn cli_error_paths_match() {
    let reference = reference_or_skip!();
    const CASES: &[&[&str]] = &[
        &["--temp-ndigits", "10"],
        &["--percent-ndigits", "10"],
        &["--fraction-ndigits", "-2"],
        &["--fraction-ndigits", "10"],
        &["--freq-ndigits", "10"],
        &["--freq-ndigits", "-2"],
        &["--temp-ndigits"],
        &["--temp-ndigits", "abc"],
        &["--definitely-not-a-flag"],
        &["--cpu-temp"],
        &["--hyfetch-preset", "transgender"],
        &["--hyfetch-mode", "8bit"],
        &["--uptime-fake", "67 days"],
        &["--local-only"],
        &["--json", "--watch"],
        &["--logo", "none", "--structure", "Command", "--pipe"],
        &["--logo", "none", "--structure", "OS", "--format", "bogus"],
        &["--logo", "none", "--structure", "OS", "--key-type", "bogus"],
    ];
    for args in CASES {
        assert_pair(reference, args, &[]);
    }
}

#[test]
fn removed_config_keys_match_reference_errors() {
    let reference = reference_or_skip!();
    let dir = std::env::temp_dir().join(format!("fastfetch-parity-removed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|err| panic!("mkdir failed: {err}"));
    let config = dir.join("config.jsonc");
    std::fs::write(&config, r#"{"logo":{"hyfetch":{"preset":"transgender"}},"modules":["OS"]}"#)
        .unwrap_or_else(|err| panic!("write config failed: {err}"));
    let config_str = config.to_str().unwrap_or_else(|| panic!("config path is not UTF-8"));
    for mode in [&["--pipe"][..], &["--format", "json"][..]] {
        let upstream = capture(&reference.path, false, &["-c", config_str, "--logo", "none"], &[]);
        let local = capture(Path::new(BIN), true, &["-c", config_str, "--logo", "none"], &[]);
        assert_captured(upstream, local, &format!("removed logo.hyfetch config {mode:?}"));
    }
    let _ = std::fs::remove_file(&config);
    let _ = std::fs::remove_dir(&dir);
}

/// Distro identities are simulated with a private mount namespace: a tmpfs is
/// mounted over `/etc` and a fixture os-release is copied into it. Both
/// binaries then read that fake distro instead of the host's, including the
/// distro logo chosen from the quirked identity.
#[cfg(target_os = "linux")]
mod distro {
    use super::*;
    use std::fs;

    const FIXTURE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/os-release");

    // Inside the namespace, `$0` is the placeholder and `$@` are the args.
    const SCRIPT: &str = "set -e\n\
        mount -t tmpfs tmpfs /etc\n\
        cp \"$FF_FIXTURE\" /etc/os-release\n\
        exec \"$FF_BIN\" \"$@\"\n";

    fn unshare_supported() -> bool {
        static SUPPORTED: OnceLock<bool> = OnceLock::new();
        *SUPPORTED.get_or_init(|| {
            Command::new("unshare")
                .args(["-Urm", "--", "true"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        })
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(FIXTURE_DIR).join(format!("{name}.release"))
    }

    fn capture_distro(
        bin: &Path,
        _parity: bool,
        os_release: &Path,
        args: &[&str],
        scenario: &[(&str, &str)],
    ) -> Captured {
        let mut command = Command::new("unshare");
        command
            .args(["-Urm", "--", "bash", "-c", SCRIPT, "fastfetch"])
            .args(args)
            .env("FF_FIXTURE", os_release)
            .env("FF_BIN", bin)
            .env("NO_CONFIG", "1")
            .env_remove("XDG_CONFIG_DIRS")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in scenario {
            command.env(key, value);
        }
        let out = command
            .output()
            .unwrap_or_else(|err| panic!("spawn unshare failed: {err}"));
        (out.stdout, out.stderr, out.status.code())
    }

    fn fixture_names() -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(FIXTURE_DIR)
            .unwrap_or_else(|err| panic!("read {FIXTURE_DIR} failed: {err}"))
            .map(|entry| {
                let path = entry.unwrap_or_else(|err| panic!("read fixture failed: {err}")).path();
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_else(|| panic!("bad fixture name: {}", path.display()))
                    .to_string()
            })
            .collect();
        names.sort();
        assert!(names.len() >= 30, "only {} distro fixtures", names.len());
        names
    }

    #[test]
    fn distro_identities_match_in_pipe_and_json_modes() {
        let reference = reference_or_skip!();
        if !unshare_supported() {
            eprintln!("skipping distro parity test; unshare -Urm is not available");
            return;
        }
        for name in fixture_names() {
            let os_release = fixture(&name);
            for args in [
                &["--pipe", "--structure", "OS"][..],
                &["--format", "json", "--structure", "OS"][..],
                &["--pipe", "--structure", "OS", "--small"][..],
            ] {
                let upstream =
                    capture_distro(&reference.path, false, &os_release, args, &[]);
                let local = capture_distro(Path::new(BIN), true, &os_release, args, &[]);
                assert_captured(upstream, local, &format!("distro={name} args={args:?}"));
            }
        }
    }

    #[test]
    fn ubuntu_flavours_match_with_xdg_config_dirs() {
        let reference = reference_or_skip!();
        if !unshare_supported() {
            eprintln!("skipping Ubuntu flavour parity test; unshare -Urm is not available");
            return;
        }
        let os_release = fixture("ubuntu");
        for dirs in [
            "/etc/xdg/kubuntu",
            "/etc/xdg/xfce",
            "/etc/xdg/mate",
            "/etc/xdg/lubuntu",
            "/etc/xdg/plasma",
            "/etc/xdg/budgie",
            "/etc/xdg/cinnamon",
            "/etc/xdg/unity",
            "/etc/xdg/sway",
        ] {
            let scenario = [("XDG_CONFIG_DIRS", dirs)];
            for args in [
                &["--pipe", "--structure", "OS"][..],
                &["--format", "json", "--structure", "OS"][..],
            ] {
                let upstream = capture_distro(&reference.path, false, &os_release, args, &scenario);
                let local = capture_distro(Path::new(BIN), true, &os_release, args, &scenario);
                assert_captured(
                    upstream,
                    local,
                    &format!("ubuntu flavour={dirs} args={args:?}"),
                );
            }
        }
    }

    /// 2.73 requires a flavour-specific marker file in /usr/share in
    /// addition to the desktop keyword. Mount a tmpfs over /usr/share in
    /// the namespace and create each marker in turn.
    #[test]
    fn ubuntu_flavours_match_with_marker_files() {
        let reference = reference_or_skip!();
        if !unshare_supported() {
            eprintln!("skipping Ubuntu marker parity test; unshare -Urm is not available");
            return;
        }
        let os_release = fixture("ubuntu");
        let flavours: &[(&str, &str, &str)] = &[
            ("/etc/xdg/kubuntu", "kubuntu-default-settings/settings.ini", ""),
            ("/etc/xdg/xfce", "xsessions/xubuntu.desktop", ""),
            ("/etc/xdg/lxqt", "xsessions/Lubuntu.desktop", ""),
            ("/etc/xdg/budgie", "glib-2.0/schemas/25_budgie-desktop-environment.gschema.override", ""),
            ("/etc/xdg/cinnamon", "glib-2.0/schemas/10_ubuntucinnamon-environment.gschema.override", ""),
            ("/etc/xdg/mate", "glib-2.0/schemas/30_ubuntu-mate.gschema.override", ""),
            ("/etc/xdg/ukui", "glib-2.0/schemas/20_ubuntukylin-default-settings.gschema.override", ""),
            ("/etc/xdg/sway", "sway/scripts/first-empty-workspace.py", ""),
            ("/etc/xdg/unity", "glib-2.0/schemas/20_ubuntu-unity.gschema.override", ""),
        ];
        const MARKER_SCRIPT: &str = "set -e\n\
            mount -t tmpfs tmpfs /etc\n\
            cp \"$FF_FIXTURE\" /etc/os-release\n\
            if [ -n \"$FF_MARKER\" ]; then\n\
                mount -t tmpfs tmpfs /usr/share\n\
                mkdir -p \"/usr/share/$(dirname \"$FF_MARKER\")\"\n\
                : > \"/usr/share/$FF_MARKER\"\n\
            fi\n\
            exec \"$FF_BIN\" \"$@\"\n";
        let capture_marker = |bin: &Path, _parity: bool, dirs: &str, marker: &str, args: &[&str]| {
            let mut command = Command::new("unshare");
            command
                .args(["-Urm", "--", "bash", "-c", MARKER_SCRIPT, "fastfetch"])
                .args(args)
                .env("FF_FIXTURE", &os_release)
                .env("FF_BIN", bin)
                    .env("FF_MARKER", marker)
                .env("XDG_CONFIG_DIRS", dirs)
                .env("NO_CONFIG", "1")
                .env_remove("XDG_CURRENT_DESKTOP")
                .env_remove("XDG_SESSION_DESKTOP")
                .env_remove("DESKTOP_SESSION")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let out = command.output().unwrap_or_else(|err| panic!("spawn unshare failed: {err}"));
            (out.stdout, out.stderr, out.status.code())
        };
        for (dirs, marker, _) in flavours {
            for args in [
                &["--pipe", "--structure", "OS"][..],
                &["--format", "json", "--structure", "OS"][..],
            ] {
                let upstream = capture_marker(&reference.path, false, dirs, marker, args);
                let local = capture_marker(Path::new(BIN), true, dirs, marker, args);
                assert_captured(upstream, local, &format!("flavour={dirs} marker={marker} args={args:?}"));
            }
        }
    }
}
