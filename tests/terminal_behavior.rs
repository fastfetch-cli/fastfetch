#![forbid(unsafe_code)]

#![cfg(unix)]

//! End-to-end regression tests for the `--disable-linewrap` fix.
//!
//! These drive the real binary through a PTY so `isatty(stdout)` is true and
//! the renderer's `\e[?7l` / `\e[?7h` toggles are observable. A plain pipe run
//! is the control case. The base arguments only isolate the run from the
//! user's config and keep the output short; none of them set the linewrap
//! option, so the default resolution path is still what gets tested.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DISABLE_WRAP: &[u8] = b"\x1b[?7l";
const RESTORE_WRAP: &[u8] = b"\x1b[?7h";

/// Two known module rows give us a first and a last line to bracket.
const BASE_ARGS: &[&str] = &["--config", "none", "--logo", "none", "--structure", "OS:Kernel"];

fn position(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

/// An owned PTY master plus its child. The child gets the slave as
/// stdin/stdout/stderr through std::process (no fork/exec or controlling
/// tty setup needed: fastfetch only checks isatty on stdout). Dropping
/// closes the master and always reaps the child, even on a test panic.
struct PtyChild {
    master: std::fs::File,
    child: Option<std::process::Child>,
}

impl PtyChild {
    fn spawn(args: &[&str], rows: u16, cols: u16) -> Result<Self, String> {
        let master_fd = rustix::pty::openpt(
            rustix::pty::OpenptFlags::RDWR | rustix::pty::OpenptFlags::NOCTTY,
        )
        .map_err(|error| format!("openpt: {error}"))?;
        rustix::pty::grantpt(&master_fd).map_err(|error| format!("grantpt: {error}"))?;
        rustix::pty::unlockpt(&master_fd).map_err(|error| format!("unlockpt: {error}"))?;
        let slave_name = rustix::pty::ptsname(&master_fd, Vec::new())
            .map_err(|error| format!("ptsname: {error}"))?;
        let master = std::fs::File::from(master_fd);
        rustix::termios::tcsetwinsize(
            &master,
            rustix::termios::Winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 },
        )
        .map_err(|error| format!("tcsetwinsize: {error}"))?;
        let slave_path = slave_name.to_str().map_err(|_| "ptsname is not UTF-8".to_string())?.to_owned();
        let slave = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&slave_path)
            .map_err(|error| format!("open slave: {error}"))?;
        let slave_in = slave.try_clone().map_err(|error| format!("clone slave: {error}"))?;
        let slave_err = slave.try_clone().map_err(|error| format!("clone slave: {error}"))?;

        let mut command = Command::new(env!("CARGO_BIN_EXE_fastfetch"));
        command
            .args(args)
            .env_remove("NO_COLOR")
            .stdin(Stdio::from(slave_in))
            .stdout(Stdio::from(slave))
            .stderr(Stdio::from(slave_err));
        let child = command.spawn().map_err(|error| format!("spawn: {error}"))?;
        Ok(Self { master, child: Some(child) })
    }

    /// Poll with a hard deadline, then drain until the slave closes. Linux
    /// reports a closed slave as EIO on the master, which is EOF here.
    /// Reads happen only after a successful poll, so no O_NONBLOCK fiddling
    /// is needed: one blocking read per ready poll returns available bytes.
    fn read_all(&self, timeout: Duration) -> Result<Vec<u8>, String> {
        use std::io::Read as _;
        let deadline = Instant::now() + timeout;
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!("PTY read timed out after {} bytes", bytes.len()));
            }
            let mut fds = [rustix::event::PollFd::new(&self.master, rustix::event::PollFlags::IN)];
            let slice_ms = remaining.as_millis().min(200);
            let ts = rustix::time::Timespec {
                tv_sec: (slice_ms / 1000) as i64,
                tv_nsec: ((slice_ms % 1000) * 1_000_000) as i64,
            };
            match rustix::event::poll(&mut fds, Some(&ts)) {
                Ok(0) => continue,
                Ok(_) => {},
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(format!("poll: {error}")),
            }
            let mut reader = &self.master;
            match reader.read(&mut chunk) {
                Ok(0) => return Ok(bytes),
                Ok(count) => bytes.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) if error.raw_os_error() == Some(libc::EIO) => return Ok(bytes),
                Err(error) => return Err(format!("read: {error}")),
            }
        }
    }

    fn reap_timeout(&mut self, timeout: Duration) -> Result<Option<i32>, String> {
        use std::os::unix::process::ExitStatusExt;
        let deadline = Instant::now() + timeout;
        loop {
            let Some(child) = self.child.as_mut() else {
                return Ok(None);
            };
            match child.try_wait() {
                Ok(Some(status)) => {
                    self.child = None;
                    let code = status
                        .code()
                        .or_else(|| status.signal().map(|sig| 128 + sig));
                    return Ok(code);
                },
                Ok(None) => {
                    if Instant::now() >= deadline {
                        return Ok(None);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                },
                Err(error) => return Err(format!("try_wait: {error}")),
            }
        }
    }
}

impl Drop for PtyChild {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn run_pty(args: &[&str], rows: u16, cols: u16, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut pty = PtyChild::spawn(args, rows, cols)?;
    let bytes = pty.read_all(timeout)?;
    let status = pty.reap_timeout(Duration::from_secs(5))?;
    assert_eq!(status, Some(0), "fastfetch exited abnormally: {status:?}");
    Ok(bytes)
}

fn piped(args: &[&str]) -> Result<std::process::Output, String> {
    Command::new(env!("CARGO_BIN_EXE_fastfetch"))
        .args(args)
        .env_remove("NO_COLOR")
        .output()
        .map_err(|error| format!("spawn piped fastfetch: {error}"))
}

#[test]
fn pty_default_emits_no_wrap_toggles() -> Result<(), String> {
    let bytes = run_pty(BASE_ARGS, 24, 45, Duration::from_secs(15))?;
    assert!(position(&bytes, DISABLE_WRAP).is_none(), "default run must not emit \\e[?7l");
    assert!(position(&bytes, RESTORE_WRAP).is_none(), "default run must not emit \\e[?7h");
    Ok(())
}

#[test]
fn pty_explicit_false_emits_neither_toggle() -> Result<(), String> {
    let mut args = BASE_ARGS.to_vec();
    args.extend(["--disable-linewrap", "false"]);
    let bytes = run_pty(&args, 24, 45, Duration::from_secs(15))?;
    assert!(position(&bytes, DISABLE_WRAP).is_none(), "false should not emit \\e[?7l");
    assert!(position(&bytes, RESTORE_WRAP).is_none(), "false should not emit \\e[?7h");
    Ok(())
}

#[test]
fn pty_explicit_true_emits_both_toggles() -> Result<(), String> {
    let mut args = BASE_ARGS.to_vec();
    args.extend(["--disable-linewrap", "true"]);
    let bytes = run_pty(&args, 24, 45, Duration::from_secs(15))?;
    assert!(position(&bytes, DISABLE_WRAP).is_some(), "true should emit \\e[?7l");
    assert!(position(&bytes, RESTORE_WRAP).is_some(), "true should emit \\e[?7h");
    Ok(())
}

#[test]
fn piped_run_emits_neither_toggle_by_default() -> Result<(), String> {
    let output = piped(BASE_ARGS)?;
    assert!(output.status.success(), "piped fastfetch failed: {:?}", output.status);
    assert!(position(&output.stdout, DISABLE_WRAP).is_none(), "pipe should not emit \\e[?7l");
    assert!(position(&output.stdout, RESTORE_WRAP).is_none(), "pipe should not emit \\e[?7h");
    Ok(())
}

#[test]
fn wrap_toggles_bracket_the_module_output() -> Result<(), String> {
    let mut args = BASE_ARGS.to_vec();
    args.extend(["--disable-linewrap", "true"]);
    let bytes = run_pty(&args, 24, 45, Duration::from_secs(15))?;
    let off = position(&bytes, DISABLE_WRAP).ok_or("missing \\e[?7l")?;
    let on = position(&bytes, RESTORE_WRAP).ok_or("missing \\e[?7h")?;
    let first_row = position(&bytes, b"OS").ok_or("first module row missing")?;
    let last_row = position(&bytes, b"Kernel").ok_or("last module row missing")?;
    assert!(off < first_row, "disable toggle must precede the first module row");
    assert!(first_row < last_row, "expected rows in structure order");
    assert!(last_row < on, "restore toggle must follow the last module row");
    Ok(())
}

#[test]
fn help_documents_linewrap_default_as_false() -> Result<(), String> {
    let full = Command::new(env!("CARGO_BIN_EXE_fastfetch"))
        .arg("--help")
        .output()
        .map_err(|error| format!("spawn --help: {error}"))?;
    assert!(full.status.success(), "--help failed: {:?}", full.status);
    assert!(
        String::from_utf8_lossy(&full.stdout).contains("--disable-linewrap"),
        "--help stopped documenting the flag"
    );

    // The verbatim help lists the flag; the specific-help entry carries its
    // default, which is what must stay in sync with the binary's behavior.
    let specific = Command::new(env!("CARGO_BIN_EXE_fastfetch"))
        .args(["-h", "disable-linewrap"])
        .output()
        .map_err(|error| format!("spawn -h disable-linewrap: {error}"))?;
    assert!(specific.status.success(), "specific help failed: {:?}", specific.status);
    assert!(
        String::from_utf8_lossy(&specific.stdout).contains("Default: false"),
        "disable-linewrap's documented default drifted from false"
    );
    Ok(())
}

#[test]
fn long_structure_under_narrow_pty_is_safe() -> Result<(), String> {
    let long_structure = vec!["UnknownModule"; 64].join(":");
    let args = [
        "--config",
        "none",
        "--logo",
        "none",
        "--disable-linewrap",
        "true",
        "--structure",
        long_structure.as_str(),
    ];
    let bytes = run_pty(&args, 24, 20, Duration::from_secs(25))?;
    assert!(position(&bytes, DISABLE_WRAP).is_some(), "narrow run is missing \\e[?7l");
    assert!(position(&bytes, RESTORE_WRAP).is_some(), "narrow run is missing \\e[?7h");
    Ok(())
}
