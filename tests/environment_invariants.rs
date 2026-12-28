#![forbid(unsafe_code)]

//! Reference-free invariants for the environment inputs the parity
//! suite sweeps (terminal-emulator env vars, shell env/launchers,
//! COLUMNS/LINES): with no fastfetch 2.73.1 available these still run
//! everywhere and assert the shapes that must hold on any host - exit
//! status 0, ANSI-free pipe output, and well-formed JSON type entries.
//! Byte-for-byte comparisons live in tests/fastfetch_parity.rs.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_fastfetch");

fn run_with_env(args: &[&str], scenario: &[(&str, &str)]) -> (String, String, bool) {
    let mut command = Command::new(BIN);
    command
        .args(args)
        .env("NO_CONFIG", "1");
    for (key, value) in scenario {
        command.env(key, value);
    }
    let out = command
        .output()
        .unwrap_or_else(|err| panic!("spawn fastfetch {args:?} failed: {err}"));
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.success(),
    )
}

const TERMINAL_SCENARIOS: &[&[(&str, &str)]] = &[
    &[("TERM", "xterm-kitty")],
    &[("TERM", "xterm-ghostty")],
    &[("TERM", "linux")],
    &[("TERM", "dumb")],
    &[("TERM_PROGRAM", "kitty"), ("TERM_PROGRAM_VERSION", "0.30.0")],
    &[("TERM_PROGRAM", "vscode"), ("TERM_PROGRAM_VERSION", "1.85.0")],
    &[("TERM_PROGRAM", "ghostty"), ("TERM_PROGRAM_VERSION", "1.2.0")],
    &[("LC_TERMINAL", "iTerm2"), ("LC_TERMINAL_VERSION", "3.5.0")],
    &[("KITTY_INSTALLATION_DIR", "/usr/lib/kitty")],
    &[("WT_SESSION", "{00000000-0000-0000-0000-000000000000}")],
    &[("ALACRITTY_SOCKET", "/tmp/alacritty.sock")],
    &[("KONSOLE_VERSION", "231200")],
    &[("GNOME_TERMINAL_SERVICE", ":1.42")],
    &[("SSH_TTY", "/dev/pts/99")],
];

#[test]
fn terminal_env_scenarios_keep_output_well_formed() {
    for scenario in TERMINAL_SCENARIOS {
        let (pipe, stderr, ok) = run_with_env(
            &["--pipe", "--structure", "Terminal", "--logo", "none"],
            scenario,
        );
        assert!(ok, "pipe Terminal failed for {scenario:?}: {stderr}");
        assert!(!pipe.contains('\u{1b}'), "pipe leaked ANSI for {scenario:?}");

        let (json, stderr, ok) = run_with_env(
            &["--format", "json", "--structure", "Terminal", "--logo", "none"],
            scenario,
        );
        assert!(ok, "json Terminal failed for {scenario:?}: {stderr}");
        assert!(
            json.contains("\"type\": \"Terminal\""),
            "json Terminal missing type entry for {scenario:?}: {json}"
        );
    }
}

const SHELL_SCENARIOS: &[&[(&str, &str)]] = &[
    &[("SHELL", "/bin/bash")],
    &[("SHELL", "/bin/zsh")],
    &[("SHELL", "/usr/bin/fish")],
    &[("SHELL", "/bin/sh")],
    &[("SHELL", "/usr/bin/nu")],
    &[("SHELL", "/usr/bin/pwsh")],
    &[("SHELL", "/usr/bin/pwsh-preview")],
    &[("SHELL", "/usr/bin/pwsh"), ("POWERSHELL_VERSION", "7.4.6")],
];

#[test]
fn shell_env_scenarios_keep_output_well_formed() {
    for scenario in SHELL_SCENARIOS {
        let (json, stderr, ok) = run_with_env(
            &["--format", "json", "--structure", "Shell", "--logo", "none"],
            scenario,
        );
        assert!(ok, "json Shell failed for {scenario:?}: {stderr}");
        assert!(
            json.contains("\"type\": \"Shell\""),
            "json Shell missing type entry for {scenario:?}: {json}"
        );
        let (pipe, stderr, ok) = run_with_env(
            &["--pipe", "--structure", "Shell", "--logo", "none"],
            scenario,
        );
        assert!(ok, "pipe Shell failed for {scenario:?}: {stderr}");
        assert!(!pipe.contains('\u{1b}'), "pipe leaked ANSI for {scenario:?}");
    }
}

#[test]
fn columns_env_scenarios_keep_pipe_output_clean() {
    for scenario in [
        &[("COLUMNS", "1")][..],
        &[("COLUMNS", "40")][..],
        &[("COLUMNS", "500")][..],
        &[("COLUMNS", "80"), ("LINES", "5")][..],
    ] {
        let (pipe, stderr, ok) =
            run_with_env(&["--pipe", "--structure", "Separator", "--logo", "arch"], scenario);
        assert!(ok, "pipe Separator failed for {scenario:?}: {stderr}");
        assert!(!pipe.contains('\u{1b}'), "pipe leaked ANSI for {scenario:?}");
        assert!(!pipe.is_empty(), "pipe Separator empty for {scenario:?}");
    }
}

/// Launch fastfetch from inside each installed POSIX shell and check
/// the Shell/Terminal JSON entries survive the ancestor walks.
#[test]
fn installed_shell_launchers_produce_shell_json() {
    let mut ran = 0;
    for shell in ["sh", "bash", "zsh", "dash"] {
        let mut command = Command::new(shell);
        command
            .args([
                "-c",
                "\"$FF_BIN\" --format json --structure Shell:Terminal --logo none",
            ])
            .env("NO_CONFIG", "1")
            .env("FF_BIN", BIN);
        match command.output() {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => panic!("spawn {shell} failed: {err}"),
            Ok(out) => {
                assert!(out.status.success(), "{shell} launcher run failed");
                let json = String::from_utf8_lossy(&out.stdout).into_owned();
                assert!(
                    json.contains("\"type\": \"Shell\""),
                    "missing Shell entry via {shell}: {json}"
                );
                assert!(
                    json.contains("\"type\": \"Terminal\""),
                    "missing Terminal entry via {shell}: {json}"
                );
                ran += 1;
            },
        }
    }
    assert!(ran > 0, "no POSIX shells found to launch fastfetch from");
}
