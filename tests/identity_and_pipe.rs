#![forbid(unsafe_code)]

//! End-to-end regression tests for the default identity and pipe behavior of
//! the Rust fastfetch implementation. Version and pipe assertions are portable.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_fastfetch");

fn run(args: &[&str]) -> (String, String, bool) {
    let out = match Command::new(BIN)
        .args(args)
        .env("NO_CONFIG", "1")
        .output()
    {
        Ok(out) => out,
        Err(err) => panic!("spawn fastfetch failed: {err}"),
    };
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.success(),
    )
}

#[test]
fn version_strings_match_fastfetch() {
    let (stdout, _, ok) = run(&["--version"]);
    assert!(ok);
    assert_eq!(stdout.trim(), format!("fastfetch 2.73.1 ({})", std::env::consts::ARCH));

    let (raw, _, ok) = run(&["--version-raw"]);
    assert!(ok);
    assert_eq!(raw.trim(), "2.73.1");
}

#[test]
fn pipe_output_is_ansi_free_and_valid() {
    for args in [
        vec!["--pipe", "--structure", "OS:Kernel"],
        vec!["--pipe", "--format", "json", "--structure", "OS:Kernel"],
        vec!["--pipe", "--structure", "Display"],
    ] {
        let (stdout, stderr, ok) = run(&args);
        assert!(ok, "{args:?}: {stderr}");
        assert!(!stdout.contains('\u{1b}'), "{args:?} leaked an escape sequence");
    }
}
