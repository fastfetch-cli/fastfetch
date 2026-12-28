//! Child-process capture ported from common/impl/processing_linux.c:
//! spawn with the selected streams sharing one pipe, poll the pipe with
//! `general.processingTimeout` milliseconds per read, and turn spawn,
//! timeout, poll, read, signal and exit-127 failures into upstream's exact
//! error strings.

use std::io::ErrorKind;
use std::os::fd::OwnedFd;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};

static PROCESSING_TIMEOUT_MS: AtomicI32 = AtomicI32::new(5000);

/// Resolved `general.processingTimeout`: default 5000, negative disables
/// the poll timeout for child processes.
pub fn timeout_ms() -> i32 {
    PROCESSING_TIMEOUT_MS.load(Ordering::Relaxed)
}

/// Set by main() after merging the config and CLI options.
pub fn set_timeout_ms(timeout: i32) {
    PROCESSING_TIMEOUT_MS.store(timeout, Ordering::Relaxed);
}

#[derive(Clone, Copy)]
pub enum OutputStream {
    Stdout,
    Stderr,
    Both,
}

#[derive(Clone, Copy)]
pub enum StdinMode {
    Inherit,
    Null,
}

pub struct ProcessResult {
    /// Bytes captured from the selected output stream(s).
    pub output: Vec<u8>,
    pub status: ExitStatus,
}

/// ffProcessSpawn + ffProcessReadOutput.
pub fn run(
    argv: &[&str],
    stream: OutputStream,
    stdin: StdinMode,
    timeout_ms: i32,
) -> Result<ProcessResult, &'static str> {
    let Some(program) = argv.first() else {
        return Err("posix_spawnp() failed");
    };

    let Ok((reader, writer)) = std::io::pipe() else {
        return Err("pipe() failed");
    };
    let writer: OwnedFd = writer.into();
    let mut child = spawn_child(program, &argv[1..], stream, stdin, writer)?;

    let timeout = if timeout_ms >= 0 {
        let millis = timeout_ms as i64;
        Some(rustix::time::Timespec {
            tv_sec: (millis / 1000) as _,
            tv_nsec: ((millis % 1000) * 1_000_000) as _,
        })
    } else {
        None
    };

    let mut output = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        if let Some(timeout) = timeout.as_ref() {
            let mut fds = [rustix::event::PollFd::new(&reader, rustix::event::PollFlags::IN)];
            match rustix::event::poll(&mut fds, Some(timeout)) {
                Ok(0) => {
                    terminate(&mut child);
                    return Err("poll(&pollfd, 1, timeout) timeout (try increasing --processing-timeout)");
                },
                Ok(_) => {
                    if fds[0].revents().contains(rustix::event::PollFlags::ERR) {
                        terminate(&mut child);
                        return Err("poll(&pollfd, 1, timeout) error: pollfd.revents & POLLERR");
                    }
                },
                Err(_) => {
                    terminate(&mut child);
                    return Err("poll(&pollfd, 1, timeout) error: pollret < 0");
                },
            }
        }

        match rustix::io::read(&reader, &mut buffer) {
            Ok(0) => break,
            Ok(read) => output.extend_from_slice(&buffer[..read]),
            Err(_) => return Err("read(childPipeFd, str, FF_PIPE_BUFSIZ) failed"),
        }
    }

    let status = match child.wait() {
        Ok(status) => status,
        Err(_) => return Err("child process exited abnormally"),
    };
    if let Some(code) = status.code() {
        if code == 127 {
            return Err("command not found");
        }
    } else {
        return Err("child process exited abnormally");
    }
    Ok(ProcessResult { output, status })
}

/// Build and spawn the child, then drop the Command so its copies of the
/// pipe write end close in the parent before ffProcessReadOutput polls.
fn spawn_child(
    program: &str,
    args: &[&str],
    stream: OutputStream,
    stdin: StdinMode,
    writer: OwnedFd,
) -> Result<Child, &'static str> {
    let mut command = Command::new(program);
    command.args(args);
    command.stdin(match stdin {
        StdinMode::Inherit => Stdio::inherit(),
        StdinMode::Null => Stdio::null(),
    });
    match stream {
        OutputStream::Stdout => {
            command.stdout(Stdio::from(writer));
            command.stderr(Stdio::null());
        },
        OutputStream::Stderr => {
            command.stdout(Stdio::null());
            command.stderr(Stdio::from(writer));
        },
        OutputStream::Both => {
            let Ok(writer_clone) = writer.try_clone() else {
                return Err("pipe() failed");
            };
            command.stdout(Stdio::from(writer));
            command.stderr(Stdio::from(writer_clone));
        },
    }

    // ffProcessSpawn swaps non-C LANG values for C.UTF-8 so tool output is
    // parseable, leaving C / C.* / en_US / en_US.* and an unset LANG alone.
    if let Some(lang) = std::env::var_os("LANG") {
        let lang = lang.to_string_lossy();
        let keep = lang.eq_ignore_ascii_case("C")
            || lang.len() >= 2 && lang.as_bytes()[..2].eq_ignore_ascii_case(b"C.")
            || lang.eq_ignore_ascii_case("en_US")
            || lang.len() >= 6 && lang.as_bytes()[..6].eq_ignore_ascii_case(b"en_US.");
        if !keep {
            command.env("LANG", "C.UTF-8");
        }
    }

    command.spawn().map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            "command not found"
        } else {
            "posix_spawnp() failed"
        }
    })
}

fn terminate(child: &mut Child) {
    let _ = rustix::process::kill_process(
        rustix::process::Pid::from_child(child),
        rustix::process::Signal::TERM,
    );
    let _ = child.wait();
}

/// ffStrbufTrimRightSpace: C `isspace` bytes only.
fn trim_right_space(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        end -= 1;
    }
    &bytes[..end]
}

fn trimmed_lossy(output: &[u8]) -> String {
    String::from_utf8_lossy(trim_right_space(output)).into_owned()
}

/// ffProcessAppendStdOut: stdout captured, stderr discarded, stdin
/// inherited, trailing whitespace trimmed.
pub fn append_stdout(argv: &[&str], timeout_ms: i32) -> Result<String, &'static str> {
    let result = run(argv, OutputStream::Stdout, StdinMode::Inherit, timeout_ms)?;
    Ok(trimmed_lossy(&result.output))
}

/// ffProcessAppendStdErr.
pub fn append_stderr(argv: &[&str], timeout_ms: i32) -> Result<String, &'static str> {
    let result = run(argv, OutputStream::Stderr, StdinMode::Inherit, timeout_ms)?;
    Ok(trimmed_lossy(&result.output))
}

/// FF_PROCESS_OUTPUT_BOTH (command module): both streams share one pipe,
/// then the result is right-trimmed like ffDetectCommand.
pub fn append_both(argv: &[&str], timeout_ms: i32) -> Result<String, &'static str> {
    let result = run(argv, OutputStream::Both, StdinMode::Inherit, timeout_ms)?;
    Ok(trimmed_lossy(&result.output))
}
