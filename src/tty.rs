//! Terminal queries through /dev/tty, ported from ffGetTerminalResponse
//! (io_unix.c): canonical mode off for the duration, request written to
//! the tty, then poll+read chunks until `parse` accepts the accumulated
//! bytes — 1s per poll, like FF_IO_TERM_RESP_WAIT_MS.

use std::io::{Read as _, Write as _};

/// vsscanf's three outcomes over the accumulated buffer: every parameter
/// assigned (success), the first assigned but the scan incomplete (the
/// caller keeps polling for more chunks), or nothing assigned (`ret == 0`
/// — upstream aborts with the vsscanf error right away).
pub(crate) enum Scan<T> {
    Matched(T),
    Partial,
    Failed,
}

/// The `\e[<y>;<x>R` cursor position report, parsed with glibc sscanf's
/// exact `%*[^0-9]%hu;%huR` semantics: the suppressed class matches a
/// NON-empty non-digit run (a leading digit, or no digits at all, is a
/// matching failure), the literal `;` must sit right after the first
/// number, `%hu` skips whitespace and accepts an optional sign before the
/// second number, and the trailing `R` never needs to match — the scan
/// succeeds once both numbers are assigned. Numbers go through strtoul
/// and truncate to 16 bits.
pub(crate) fn parse_cpr(buffer: &[u8]) -> Scan<(u16, u16)> {
    let is_space = |b: u8| matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    // %hu: optional sign, then base-10 digits (required), strtoul's
    // negation and ULONG_MAX-on-overflow behavior included.
    let scan_u16 = |mut position: usize, skip_space: bool| -> Scan<(u16, usize)> {
        if skip_space {
            while position < buffer.len() && is_space(buffer[position]) {
                position += 1;
            }
        }
        let negative = buffer.get(position) == Some(&b'-');
        if matches!(buffer.get(position), Some(b'-') | Some(b'+')) {
            position += 1;
        }
        let begin = position;
        while position < buffer.len() && buffer[position].is_ascii_digit() {
            position += 1;
        }
        if position == begin {
            // %hu unassigned: ret stays 0 for the first number (a hard
            // failure) and 1 for the second (keep reading).
            return Scan::Failed;
        }
        let magnitude = std::str::from_utf8(&buffer[begin..position])
            .ok()
            .and_then(|text| text.parse::<u32>().ok())
            .unwrap_or(u32::MAX);
        let signed = if negative {
            -(magnitude as i64)
        } else {
            magnitude as i64
        };
        Scan::Matched((signed as u32 as u16, position))
    };
    // %*[^0-9]: everything up to the first digit, at least one byte.
    if buffer.first().is_some_and(|b| b.is_ascii_digit()) {
        return Scan::Failed;
    }
    let mut position = 0usize;
    while position < buffer.len() && !buffer[position].is_ascii_digit() {
        position += 1;
    }
    if position == buffer.len() {
        // %hu#1 hits end of input: glibc returns EOF (-1).
        return Scan::Failed;
    }
    let (y, after) = match scan_u16(position, false) {
        Scan::Matched(value) => value,
        Scan::Partial => return Scan::Partial,
        Scan::Failed => return Scan::Failed,
    };
    if buffer.get(after) != Some(&b';') {
        // The literal ';' unmatched: y assigned, ret = 1, keep reading.
        return Scan::Partial;
    }
    match scan_u16(after + 1, true) {
        Scan::Matched((x, _)) => Scan::Matched((y, x)),
        // %hu#2 unassigned keeps ret at 1: wait for more chunks.
        _ => Scan::Partial,
    }
}

fn open_tty() -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY | libc::O_CLOEXEC)
        .open("/dev/tty")
        .ok()
}

/// Writes `request` to /dev/tty and reads the answer, parsed per chunk
/// over the accumulated bytes; the error strings are ffGetTerminalResponse's.
pub(crate) fn response_with<T>(request: &[u8], parse: impl Fn(&[u8]) -> Scan<T>) -> Result<T, &'static str> {
    let Some(file) = open_tty() else {
        return Err("open(\"/dev/tty\", O_RDWR | O_NOCTTY | O_CLOEXEC) failed");
    };
    let Ok(old_term) = rustix::termios::tcgetattr(&file) else {
        return Err("tcgetattr(STDIN_FILENO, &oldTerm) failed");
    };
    let mut new_term = old_term.clone();
    new_term.local_modes.remove(
        rustix::termios::LocalModes::ICANON | rustix::termios::LocalModes::ECHO,
    );
    if rustix::termios::tcsetattr(&file, rustix::termios::OptionalActions::Flush, &new_term).is_err() {
        return Err("tcsetattr(STDIN_FILENO, TCSAFLUSH, &newTerm)");
    }
    // ffWriteFDData's failure is unchecked upstream; a dead tty then
    // fails at the poll below, like this fallthrough does.
    let mut written = 0usize;
    while written < request.len() {
        match (&file).write(&request[written..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => written += n,
        }
    }
    let outcome = poll_response(&file, &parse);
    let _ = rustix::termios::tcsetattr(&file, rustix::termios::OptionalActions::Flush, &old_term);
    outcome
}

/// The poll+read loop behind ffGetTerminalResponse: one poll before the
/// first read, another before every further chunk, and vsscanf's ret
/// mapped onto the Scan outcomes.
fn poll_response<T>(file: &std::fs::File, parse: impl Fn(&[u8]) -> Scan<T>) -> Result<T, &'static str> {
    let poll = |file: &std::fs::File| -> bool {
        let mut fds = [rustix::event::PollFd::new(file, rustix::event::PollFlags::IN)];
        let timeout = rustix::time::Timespec { tv_sec: 1, tv_nsec: 0 };
        rustix::event::poll(&mut fds, Some(&timeout)).is_ok_and(|n| n > 0)
    };
    if !poll(file) {
        return Err("poll(/dev/tty) timeout or failed");
    }
    let mut buffer = Vec::with_capacity(1024);
    loop {
        // The upstream read buffer is a 1024-byte stack array: once full
        // the read length hits zero and fails like an empty read.
        let room = 1023usize.saturating_sub(buffer.len());
        if room == 0 {
            return Err("read(STDIN_FILENO, buffer, sizeof(buffer) - 1) failed");
        }
        let mut chunk = [0u8; 1024];
        let mut reader = file;
        let n = match reader.read(&mut chunk[..room]) {
            Ok(0) | Err(_) => {
                return Err("read(STDIN_FILENO, buffer, sizeof(buffer) - 1) failed");
            },
            Ok(n) => n,
        };
        buffer.extend_from_slice(&chunk[..n]);
        match parse(&buffer) {
            Scan::Matched(value) => return Ok(value),
            Scan::Failed => return Err("vsscanf(buffer, format, args) failed"),
            Scan::Partial => {},
        }
        if !poll(file) {
            return Err("poll(/dev/tty) timeout or failed");
        }
    }
}

/// Writes `request` to /dev/tty and reads the answer, parsed per chunk
/// over the accumulated bytes; None when the tty is unavailable or the
/// answer never parses.
pub(crate) fn response<T>(request: &[u8], parse: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
    response_with(request, |buffer| match parse(buffer) {
        Some(value) => Scan::Matched(value),
        None => Scan::Partial,
    })
    .ok()
}
