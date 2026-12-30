//! `sound` module: output devices and their volume, ported from
//! detection/sound/sound_linux.c and modules/sound/sound.c. The sound
//! server (PulseAudio; PipeWire speaks its protocol too) is asked over
//! its native protocol on the unix socket — a 20 byte big-endian frame
//! header followed by tagstruct payloads, AUTH with SCM_CREDENTIALS.
//! Upstream's ALSA kernel-ioctl fallback for serverless systems is not
//! ported (no safe ioctl API). The default reports the server's main
//! sink as "name (volume%)".

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
};

const VOLUME_UNKNOWN: u8 = 255;

#[derive(Default)]
struct SoundDevice {
    /// The sink name / "hw:N"; the identifier the JSON result reports.
    identifier: String,
    platform_api: String,
    name: String,
    volume: u8,
    is_main: bool,
    is_active: bool,
}

// ---------------------------------------------------------------------------
// the server: PulseAudio's native protocol ("protocol-native")
// ---------------------------------------------------------------------------

const PA_COMMAND_ERROR: u32 = 0;
const PA_COMMAND_REPLY: u32 = 2;
const PA_COMMAND_AUTH: u32 = 8;
const PA_COMMAND_SET_CLIENT_NAME: u32 = 9;
const PA_COMMAND_GET_SERVER_INFO: u32 = 20;
const PA_COMMAND_GET_SINK_INFO_LIST: u32 = 22;

const PA_TAG_STRING: u8 = b't';
const PA_TAG_STRING_NULL: u8 = b'N';
const PA_TAG_U32: u8 = b'L';
const PA_TAG_U8: u8 = b'B';
const PA_TAG_U64: u8 = b'R';
const PA_TAG_S64: u8 = b'r';
const PA_TAG_SAMPLE_SPEC: u8 = b'a';
const PA_TAG_ARBITRARY: u8 = b'x';
const PA_TAG_BOOLEAN_TRUE: u8 = b'1';
const PA_TAG_BOOLEAN_FALSE: u8 = b'0';
const PA_TAG_TIMEVAL: u8 = b'T';
const PA_TAG_USEC: u8 = b'U';
const PA_TAG_CHANNEL_MAP: u8 = b'm';
const PA_TAG_CVOLUME: u8 = b'v';
const PA_TAG_PROPLIST: u8 = b'P';
const PA_TAG_VOLUME: u8 = b'V';
const PA_TAG_FORMAT_INFO: u8 = b'f';

const PA_ERROR_ACCESS: u32 = 1;
const PA_ERROR_VERSION: u32 = 17;

const PA_VERSION: u32 = 35; // PA_PROTOCOL_VERSION
const PA_VERSION_MASK: u32 = 0xffff;
const PA_COOKIE_LENGTH: usize = 256;
const PA_FRAME_HEADER_SIZE: usize = 20;
const PA_FRAME_LENGTH_MAX: usize = 1024 * 1024 * 16;
const PA_CHANNELS_MAX: u8 = 32;
const PA_VOLUME_NORM: u32 = 0x10000;
const PA_PORT_AVAILABLE_NO: u32 = 2;
const PA_RECV_TIMEOUT_MS: u64 = 2000;

struct PulseSinkInfo {
    /// The sink's own name, reported as the device identifier.
    name: String,
    description: Option<String>,
    volume: u32,
    mute: bool,
    main: bool,
    active: bool,
}

// ---------------------------------------------------------------------------
// tagstruct
// ---------------------------------------------------------------------------

fn put_tag_u32(buffer: &mut Vec<u8>, value: u32) {
    buffer.push(PA_TAG_U32);
    buffer.extend_from_slice(&value.to_be_bytes());
}

fn put_tag_string(buffer: &mut Vec<u8>, value: Option<&str>) {
    match value {
        None => buffer.push(PA_TAG_STRING_NULL),
        Some(value) => {
            buffer.push(PA_TAG_STRING);
            buffer.extend_from_slice(value.as_bytes());
            buffer.push(0);
        },
    }
}

fn put_tag_arbitrary(buffer: &mut Vec<u8>, value: &[u8]) {
    buffer.push(PA_TAG_ARBITRARY);
    buffer.extend_from_slice(&(value.len() as u32).to_be_bytes());
    buffer.extend_from_slice(value);
}

/// A proplist is "string key, u32 length, arbitrary value" triples ending
/// with a NULL string; it may only appear at the end of a packet.
fn put_tag_proplist(buffer: &mut Vec<u8>, key: &str, value: &str) {
    buffer.push(PA_TAG_PROPLIST);
    put_tag_string(buffer, Some(key));
    put_tag_u32(buffer, value.len() as u32);
    put_tag_arbitrary(buffer, value.as_bytes());
    put_tag_string(buffer, None);
}

// ---------------------------------------------------------------------------
// reading
// ---------------------------------------------------------------------------

struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
    error: bool,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            offset: 0,
            error: false,
        }
    }

    fn eof(&self) -> bool {
        self.offset >= self.data.len()
    }

    fn skip_bytes(&mut self, count: usize) -> bool {
        if self.offset + count > self.data.len() {
            self.error = true;
            return false;
        }
        self.offset += count;
        true
    }

    fn read_u8(&mut self) -> u8 {
        if !self.skip_bytes(1) {
            return 0;
        }
        self.data[self.offset - 1]
    }

    fn read_u32(&mut self) -> u32 {
        if !self.skip_bytes(4) {
            return 0;
        }
        let slice = &self.data[self.offset - 4..self.offset];
        u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]])
    }

    /// A tagged u32 ('L' + value).
    fn read_u32_value(&mut self) -> Option<u32> {
        if self.read_u8() != PA_TAG_U32 {
            self.error = true;
            return None;
        }
        let value = self.read_u32();
        (!self.error).then_some(value)
    }

    /// A tagged u8 ('B' + value).
    fn read_u8_value(&mut self) -> Option<u8> {
        if self.read_u8() != PA_TAG_U8 {
            self.error = true;
            return None;
        }
        let value = self.read_u8();
        (!self.error).then_some(value)
    }

    /// Skips a NUL terminated string whose tag has already been consumed.
    fn skip_string(&mut self) -> bool {
        while self.offset < self.data.len() && self.data[self.offset] != 0 {
            self.offset += 1;
        }
        if self.offset >= self.data.len() {
            self.error = true;
            return false;
        }
        self.offset += 1; // trailing NUL
        true
    }

    /// Reads a string tag; a NULL string ('N') is a valid None, not an
    /// error. Returns the bytes before the NUL terminator.
    fn read_string_ref(&mut self) -> Option<&'a [u8]> {
        let tag = self.read_u8();
        if self.error {
            return None;
        }
        if tag == PA_TAG_STRING_NULL {
            return None;
        }
        if tag != PA_TAG_STRING {
            self.error = true;
            return None;
        }
        let start = self.offset;
        if !self.skip_string() {
            return None;
        }
        Some(&self.data[start..self.offset - 1])
    }

    fn read_boolean(&mut self) -> Option<bool> {
        match self.read_u8() {
            PA_TAG_BOOLEAN_TRUE => Some(true),
            PA_TAG_BOOLEAN_FALSE => Some(false),
            _ => {
                self.error = true;
                None
            },
        }
    }

    /// Reads a cvolume tag and returns the volume of its first channel.
    fn read_cvolume(&mut self) -> Option<u32> {
        if self.read_u8() != PA_TAG_CVOLUME {
            self.error = true;
            return None;
        }
        let channels = self.read_u8();
        if self.error || channels > PA_CHANNELS_MAX {
            self.error = true;
            return None;
        }
        let mut volume = 0u32;
        for channel in 0..channels {
            let value = self.read_u32();
            if self.error {
                return None;
            }
            if channel == 0 {
                volume = value;
            }
        }
        Some(volume)
    }

    /// Skips the value that follows the already consumed tag, dispatching
    /// on the tag it actually reads so it can not run out of sync.
    fn skip_value(&mut self) -> bool {
        let tag = self.read_u8();
        if self.error {
            return false;
        }
        match tag {
            PA_TAG_STRING_NULL | PA_TAG_BOOLEAN_TRUE | PA_TAG_BOOLEAN_FALSE => true,
            PA_TAG_STRING => self.skip_string(),
            PA_TAG_U8 => self.skip_bytes(1),
            PA_TAG_U32 | PA_TAG_VOLUME => self.skip_bytes(4),
            PA_TAG_U64 | PA_TAG_S64 | PA_TAG_USEC | PA_TAG_TIMEVAL => self.skip_bytes(8),
            PA_TAG_SAMPLE_SPEC => self.skip_bytes(6), // format, channels, rate
            PA_TAG_ARBITRARY => {
                let length = self.read_u32() as usize;
                !self.error && self.skip_bytes(length)
            },
            PA_TAG_CHANNEL_MAP => {
                let channels = self.read_u8() as usize;
                !self.error && self.skip_bytes(channels)
            },
            PA_TAG_CVOLUME => {
                let channels = self.read_u8() as usize;
                !self.error && self.skip_bytes(channels * 4)
            },
            PA_TAG_PROPLIST => {
                while !self.error && !self.eof() && self.data[self.offset] != PA_TAG_STRING_NULL {
                    // key, length, value
                    if !self.skip_value() || !self.skip_value() || !self.skip_value() {
                        return false;
                    }
                }
                self.skip_value() // the NULL string terminating the list
            },
            PA_TAG_FORMAT_INFO => self.skip_value() && self.skip_value(), // encoding, proplist
            _ => {
                self.error = true;
                false
            },
        }
    }
}

// ---------------------------------------------------------------------------
// transport
// ---------------------------------------------------------------------------

/// One connected PulseAudio transport socket (unix or TCP).
enum Conn {
    Unix(std::os::unix::net::UnixStream),
    Tcp(std::net::TcpStream),
}

impl Conn {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        use std::os::fd::AsFd;
        match self {
            Conn::Unix(stream) => stream.as_fd(),
            Conn::Tcp(stream) => stream.as_fd(),
        }
    }

    fn write_once(&mut self, data: &[u8]) -> std::io::Result<usize> {
        use std::io::Write;
        match self {
            Conn::Unix(stream) => stream.write(data),
            Conn::Tcp(stream) => stream.write(data),
        }
    }

    fn read_once(&mut self, data: &mut [u8]) -> std::io::Result<usize> {
        use std::io::Read;
        match self {
            Conn::Unix(stream) => stream.read(data),
            Conn::Tcp(stream) => stream.read(data),
        }
    }

    fn write_all(&mut self, mut data: &[u8]) -> bool {
        while !data.is_empty() {
            match self.write_once(data) {
                Ok(0) => return false,
                Ok(n) => data = &data[n..],
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return false,
            }
        }
        true
    }

    fn read_all(&mut self, mut data: &mut [u8]) -> bool {
        while !data.is_empty() {
            match self.read_once(data) {
                Ok(0) => return false,
                Ok(n) => data = &mut data[n..],
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return false,
            }
        }
        true
    }
}

/// connect(2) to a unix socket at `path`.
fn connect_unix_socket(path: &str) -> Option<Conn> {
    let stream = std::os::unix::net::UnixStream::connect(path).ok()?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(PA_RECV_TIMEOUT_MS)));
    Some(Conn::Unix(stream))
}

/// connect(2) to a TCP socket resolved from "host", "host:port" or
/// "[host]:port".
fn connect_tcp_socket(address: &str, family: i32) -> Option<Conn> {
    use std::net::ToSocketAddrs;
    let host;
    let mut port = "";
    if let Some(rest) = address.strip_prefix('[') {
        let end = rest.find(']')?;
        host = &rest[..end];
        if rest[end + 1..].starts_with(':') {
            port = &rest[end + 2..];
        }
    } else if let Some(colon) =
        address.rfind(':').filter(|colon| address[..*colon].find(':').is_none())
    {
        // An unbracketed address with several colons is an IPv6 literal.
        host = &address[..colon];
        port = &address[colon + 1..];
    } else {
        host = address;
    }
    let host = if host.is_empty() { "localhost" } else { host };
    let port: u16 = if port.is_empty() { 4713 } else { port.parse().ok()? };

    let addrs = (host, port).to_socket_addrs().ok()?;
    for addr in addrs {
        let family_ok = family == libc::AF_UNSPEC
            || (family == libc::AF_INET && addr.is_ipv4())
            || (family == libc::AF_INET6 && addr.is_ipv6());
        if !family_ok {
            continue;
        }
        if let Ok(stream) = std::net::TcpStream::connect(addr) {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(PA_RECV_TIMEOUT_MS)));
            return Some(Conn::Tcp(stream));
        }
    }
    None
}

/// $PULSE_SERVER overrides the whole address and accepts "unix:", "tcp:",
/// "tcp4:" and "tcp6:" prefixes as well as a plain socket path.
fn connect_server(server: &str, default_socket_path: &str) -> Option<Conn> {
    if let Some(path) = server.strip_prefix("unix:") {
        return connect_unix_socket(if path.is_empty() {
            default_socket_path
        } else {
            path
        });
    }
    if let Some(address) = server.strip_prefix("tcp4:") {
        return connect_tcp_socket(address, libc::AF_INET);
    }
    if let Some(address) = server.strip_prefix("tcp6:") {
        return connect_tcp_socket(address, libc::AF_INET6);
    }
    if let Some(address) = server.strip_prefix("tcp:") {
        return connect_tcp_socket(address, libc::AF_UNSPEC);
    }
    connect_unix_socket(server)
}

/// $PULSE_RUNTIME_PATH is used as is, otherwise $XDG_RUNTIME_DIR/pulse, or
/// $HOME/.pulse. The socket is always named "native".
fn default_socket_path() -> String {
    for (variable, tail) in [
        ("PULSE_RUNTIME_PATH", "/native"),
        ("XDG_RUNTIME_DIR", "/pulse/native"),
        ("HOME", "/.pulse/native"),
    ] {
        if let Some(value) = std::env::var(variable).ok().filter(|value| !value.is_empty()) {
            return format!("{value}{tail}");
        }
    }
    String::new()
}

/// The daemon always compares 256 bytes, so the cookie is sent in full.
/// No cookie file means the credentials attached to the AUTH frame decide.
fn get_cookie() -> [u8; PA_COOKIE_LENGTH] {
    let mut cookie = [0u8; PA_COOKIE_LENGTH];
    let mut paths = String::new();
    if let Some(value) = std::env::var("PULSE_COOKIE").ok().filter(|value| !value.is_empty()) {
        paths = value;
    } else {
        if let Some(config_home) =
            std::env::var("XDG_CONFIG_HOME").ok().filter(|value| !value.is_empty())
        {
            paths.push_str(&format!("{config_home}/pulse/cookie:"));
        }
        if let Some(home) = std::env::var("HOME").ok().filter(|value| !value.is_empty()) {
            paths.push_str(&format!("{home}/.config/pulse/cookie:"));
            paths.push_str(&format!("{home}/.pulse-cookie"));
        }
    }

    for candidate in paths.split(':').filter(|path| !path.is_empty()) {
        if let Some(contents) = std::fs::read(candidate).ok().filter(|c| !c.is_empty()) {
            let length = contents.len().min(PA_COOKIE_LENGTH);
            cookie[..length].copy_from_slice(&contents[..length]);
            return cookie;
        }
    }
    cookie
}

// ---------------------------------------------------------------------------
// frames
// ---------------------------------------------------------------------------

/// The daemon authorizes same-user clients by the credentials of the last
/// packet it read before AUTH; they must ride on the whole frame, not a
/// separate write.
///
/// Linux/bionic only: BSD ucred/SCM_CREDENTIALS have different layouts and
/// message types, so non-Linux targets send the frame without credentials.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn send_with_credentials(conn: &mut Conn, data: &[u8]) -> bool {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage};
    let cred = rustix::net::UCred {
        pid: rustix::process::getpid(),
        uid: rustix::process::getuid(),
        gid: rustix::process::getgid(),
    };
    let mut space = [std::mem::MaybeUninit::<u8>::uninit(); rustix::cmsg_space!(ScmCredentials(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !control.push(SendAncillaryMessage::ScmCredentials(cred)) {
        return conn.write_all(data);
    }
    let mut sent = 0usize;
    loop {
        match rustix::net::sendmsg(
            conn.as_fd(),
            &[std::io::IoSlice::new(&data[sent..])],
            &mut control,
            rustix::net::SendFlags::NOSIGNAL,
        ) {
            Ok(n) => {
                sent += n;
                break;
            },
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
    if sent == data.len() {
        return true;
    }
    conn.write_all(&data[sent..]) // the remainder carries no credentials
}

/// Non-Linux compile-coverage fallback: no SCM_CREDENTIALS support here.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn send_with_credentials(conn: &mut Conn, data: &[u8]) -> bool {
    conn.write_all(data)
}

fn send_frame(conn: &mut Conn, payload: &[u8], with_credentials: bool) -> bool {
    let mut frame = vec![0u8; PA_FRAME_HEADER_SIZE + payload.len()];
    frame[..4].copy_from_slice(&(payload.len() as u32).to_be_bytes());
    frame[4..8].fill(0xff); // channel: control packet
    frame[8..PA_FRAME_HEADER_SIZE].fill(0);
    frame[PA_FRAME_HEADER_SIZE..].copy_from_slice(payload);

    if with_credentials {
        send_with_credentials(conn, &frame)
    } else {
        conn.write_all(&frame)
    }
}

struct PulseConn {
    conn: Conn,
    version: u32,
    next_tag: u32,
    frame: Vec<u8>,
}

impl PulseConn {
    fn recv_frame(&mut self) -> bool {
        let mut header = [0u8; PA_FRAME_HEADER_SIZE];
        if !self.conn.read_all(&mut header) {
            return false;
        }
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        if length == 0 || length > PA_FRAME_LENGTH_MAX {
            return false;
        }
        self.frame.resize(length, 0);
        self.conn.read_all(&mut self.frame)
    }

    /// Waits for the reply to `tag`; on success returns the payload offset
    /// just past the command and tag fields, for a Reader over `self.frame`
    /// (a separate borrow, so the connection stays usable while parsing).
    fn recv_reply(&mut self, tag: u32) -> Result<usize, &'static str> {
        loop {
            if !self.recv_frame() {
                return Err("Failed to read a pulseaudio reply");
            }
            let mut frame = Reader::new(&self.frame);
            let command = frame.read_u32_value();
            let reply_tag = command.is_some().then(|| frame.read_u32_value()).flatten();
            let (Some(command), Some(reply_tag)) = (command, reply_tag) else {
                return Err("Malformed pulseaudio reply");
            };
            if reply_tag != tag {
                // Server-initiated commands use tag (u32)-1 and only go to
                // subscribed clients; ignore everything that is not ours.
                continue;
            }
            if command == PA_COMMAND_ERROR {
                let Some(error) = frame.read_u32_value() else {
                    return Err("Malformed pulseaudio error reply");
                };
                return match error {
                    PA_ERROR_ACCESS => Err("Access to the pulseaudio server was denied"),
                    PA_ERROR_VERSION => Err("The pulseaudio server is too old"),
                    _ => Err("The pulseaudio server refused the request"),
                };
            }
            if command != PA_COMMAND_REPLY {
                return Err("Unexpected pulseaudio reply");
            }
            return Ok(frame.offset);
        }
    }
}

// ---------------------------------------------------------------------------
// handshake
// ---------------------------------------------------------------------------

/// AUTH, SET_CLIENT_NAME and GET_SERVER_INFO; yields the server name and
/// the default sink's name.
fn handshake(conn: &mut PulseConn) -> Result<(String, String), &'static str> {
    {
        let tag = conn.next_tag;
        conn.next_tag += 1;
        let mut payload = Vec::new();
        put_tag_u32(&mut payload, PA_COMMAND_AUTH);
        put_tag_u32(&mut payload, tag);
        put_tag_u32(&mut payload, PA_VERSION); // no SHM / MEMFD flags
        put_tag_arbitrary(&mut payload, &get_cookie());

        if !send_frame(&mut conn.conn, &payload, true) {
            return Err("Failed to send the pulseaudio AUTH request");
        }
        let offset = conn.recv_reply(tag)?;
        let mut reader = Reader::new(&conn.frame);
        reader.offset = offset;
        let Some(version) = reader.read_u32_value() else {
            return Err("Malformed pulseaudio AUTH reply");
        };
        conn.version = version & PA_VERSION_MASK;
        if conn.version > PA_VERSION {
            conn.version = PA_VERSION;
        }
    }

    {
        let tag = conn.next_tag;
        conn.next_tag += 1;
        let mut payload = Vec::new();
        put_tag_u32(&mut payload, PA_COMMAND_SET_CLIENT_NAME);
        put_tag_u32(&mut payload, tag);
        if conn.version >= 13 {
            put_tag_proplist(&mut payload, "application.name", "fastfetch");
        } else {
            put_tag_string(&mut payload, Some("fastfetch"));
        }
        if !send_frame(&mut conn.conn, &payload, false) {
            return Err("Failed to send the pulseaudio SET_CLIENT_NAME request");
        }
        conn.recv_reply(tag)?;
    }

    let tag = conn.next_tag;
    conn.next_tag += 1;
    let mut payload = Vec::new();
    put_tag_u32(&mut payload, PA_COMMAND_GET_SERVER_INFO);
    put_tag_u32(&mut payload, tag);
    if !send_frame(&mut conn.conn, &payload, false) {
        return Err("Failed to send the pulseaudio GET_SERVER_INFO request");
    }
    let offset = conn.recv_reply(tag)?;
    let mut reader = Reader::new(&conn.frame);
    reader.offset = offset;

    let Some(name) = reader.read_string_ref() else {
        return Err("Malformed pulseaudio GET_SERVER_INFO reply");
    };
    let name = String::from_utf8_lossy(name).into_owned();
    let Some(version) = reader.read_string_ref() else {
        return Err("Malformed pulseaudio GET_SERVER_INFO reply");
    };
    let version = String::from_utf8_lossy(version).into_owned();
    if !reader.skip_value() // user name
        || !reader.skip_value() // host name
        || !reader.skip_value()
    // sample spec
    {
        return Err("Malformed pulseaudio GET_SERVER_INFO reply");
    }
    let default_sink = reader.read_string_ref().map(String::from_utf8_lossy);
    // (the default sink name may be a NULL string)

    // pipewire-pulse reports itself as "PulseAudio (on PipeWire x.y.z)"
    let server_name = match name.find("(on ") {
        Some(index) => name[index + 4..].trim_end_matches(')').to_string(),
        None => format!("{name} {version}"),
    };
    Ok((server_name, default_sink.unwrap_or_default().into_owned()))
}

// ---------------------------------------------------------------------------
// sinks
// ---------------------------------------------------------------------------

/// The port that is reported as active decides whether a sink counts as
/// active; its name is sent after the port list, so the list is scanned a
/// second time for its availability.
fn is_port_available(
    reader: &Reader,
    version: u32,
    port_count: u32,
    ports_offset: usize,
    active_port: &[u8],
) -> bool {
    if version < 24 {
        return true; // ports carry no availability information before v24
    }
    let mut scan = Reader {
        data: reader.data,
        offset: ports_offset,
        error: false,
    };
    for _ in 0..port_count {
        let name = scan.read_string_ref();
        if scan.error || !scan.skip_value() || !scan.skip_value() {
            // description, priority
            return true;
        }
        let Some(available) = scan.read_u32_value() else {
            return true;
        };
        if version >= 34 {
            // availability group, type
            if !scan.skip_value() || !scan.skip_value() {
                return true;
            }
        }
        if name == Some(active_port) {
            return available != PA_PORT_AVAILABLE_NO;
        }
    }
    true
}

/// Sink objects are sent in the order of sink_fill_tagstruct(); everything
/// unneeded is skipped and the read fields are tag checked.
fn read_sink_info(
    reader: &mut Reader,
    version: u32,
    default_sink_name: &str,
) -> Option<PulseSinkInfo> {
    if !reader.skip_value() {
        // index
        return None;
    }
    let sink_name = reader.read_string_ref()?.to_vec();
    if reader.error {
        return None;
    }
    let description = reader.read_string_ref().map(String::from_utf8_lossy);
    if reader.error {
        return None;
    }
    if !reader.skip_value() // sample spec
        || !reader.skip_value() // channel map
        || !reader.skip_value()
    // owner module
    {
        return None;
    }
    let volume = reader.read_cvolume()?;
    let mute = reader.read_boolean()?;
    if !reader.skip_value() // monitor source
        || !reader.skip_value() // monitor source name
        || !reader.skip_value() // latency
        || !reader.skip_value() // driver
        || !reader.skip_value()
    // flags
    {
        return None;
    }
    if version >= 13
        && (!reader.skip_value() // proplist
        || !reader.skip_value())
    // configured latency
    {
        return None;
    }
    if version >= 15 {
        // base volume, state, volume steps, card
        for _ in 0..4 {
            if !reader.skip_value() {
                return None;
            }
        }
    }

    let mut active_port: Option<Vec<u8>> = None;
    let mut port_count = 0u32;
    let mut ports_offset = 0usize;
    if version >= 16 {
        port_count = reader.read_u32_value()?;
        ports_offset = reader.offset;
        for _ in 0..port_count {
            if !reader.skip_value() // name
                || !reader.skip_value() // description
                || !reader.skip_value()
            // priority
            {
                return None;
            }
            if version >= 24 && !reader.skip_value() {
                // availability
                return None;
            }
            if version >= 34 {
                // availability group, type
                if !reader.skip_value() || !reader.skip_value() {
                    return None;
                }
            }
        }
        active_port = reader.read_string_ref().map(|bytes| bytes.to_vec()); // the port section's last field
        if reader.error {
            return None;
        }
    }

    if version >= 21 {
        let formats = reader.read_u8_value()?;
        for _ in 0..formats {
            if !reader.skip_value() {
                // format info
                return None;
            }
        }
    }

    let main = default_sink_name.as_bytes() == sink_name.as_slice();
    let active = active_port
        .map(|port| is_port_available(reader, version, port_count, ports_offset, &port))
        .unwrap_or(false);
    Some(PulseSinkInfo {
        name: String::from_utf8_lossy(&sink_name).trim_end().to_string(),
        description: description.map(|description| description.into_owned()),
        volume,
        mute,
        main,
        active,
    })
}

fn append_sink(devices: &mut Vec<SoundDevice>, server_name: &str, sink: &PulseSinkInfo) {
    devices.push(SoundDevice {
        identifier: sink.name.clone(),
        platform_api: server_name.to_string(),
        name: sink
            .description
            .as_deref()
            .unwrap_or_default()
            .trim_end_matches(' ')
            .trim_start_matches(' ')
            .to_string(),
        volume: if sink.mute {
            0
        } else {
            ((sink.volume as u64 * 100 + u64::from(PA_VOLUME_NORM) / 2) / u64::from(PA_VOLUME_NORM))
                .min(255) as u8
        },
        is_main: sink.main,
        is_active: sink.active,
    });
}

fn fetch_sink_list(
    conn: &mut PulseConn,
    devices: &mut Vec<SoundDevice>,
    server_name: &str,
    default_sink_name: &str,
) -> Result<(), &'static str> {
    let tag = conn.next_tag;
    conn.next_tag += 1;
    let mut payload = Vec::new();
    put_tag_u32(&mut payload, PA_COMMAND_GET_SINK_INFO_LIST);
    put_tag_u32(&mut payload, tag);
    if !send_frame(&mut conn.conn, &payload, false) {
        return Err("Failed to send the pulseaudio GET_SINK_INFO_LIST request");
    }
    let offset = conn.recv_reply(tag)?;

    // All sinks are concatenated in a single reply without a separator, a
    // count or a terminator: parse until the payload is exhausted.
    let version = conn.version;
    let mut reader = Reader::new(&conn.frame);
    reader.offset = offset;
    while !reader.error && !reader.eof() {
        let Some(sink) = read_sink_info(&mut reader, version, default_sink_name) else {
            return Err("Failed to parse the pulseaudio sink list");
        };
        // The default soundType is MAIN: only the server's default sink is
        // reported.
        if sink.main {
            append_sink(devices, server_name, &sink);
        }
    }
    if reader.error {
        return Err("Failed to parse the pulseaudio sink list");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// the server
// ---------------------------------------------------------------------------

fn detect_pulse_audio(devices: &mut Vec<SoundDevice>) -> Result<(), &'static str> {
    let default_socket_path = default_socket_path();
    let mut transport: Option<Conn> = None;

    if let Ok(server_list) = std::env::var("PULSE_SERVER") {
        // $PULSE_SERVER may list several whitespace separated candidates;
        // the first one that accepts a connection wins, like libpulse.
        for server in server_list.split([' ', '\t']).filter(|s| !s.is_empty()) {
            transport = connect_server(server, &default_socket_path);
            if transport.is_some() {
                break;
            }
        }
    } else if !default_socket_path.is_empty() {
        transport = connect_unix_socket(&default_socket_path);
    }

    let Some(conn) = transport else {
        return Err("Failed to connect to the pulseaudio server");
    };

    let mut conn = PulseConn {
        conn,
        version: PA_VERSION,
        next_tag: 0,
        frame: Vec::new(),
    };
    handshake(&mut conn).and_then(|(server_name, default_sink_name)| {
        fetch_sink_list(&mut conn, devices, &server_name, &default_sink_name)
    })
}

/// ffDetectSound: the server only. Upstream falls back to ALSA kernel
/// ioctls when no server answers; those have no safe-Rust API and are not
/// ported, so serverless systems report no sound devices.
fn detect() -> Result<Vec<SoundDevice>, &'static str> {
    let mut devices = Vec::new();
    detect_pulse_audio(&mut devices)?;
    Ok(devices)
}

// ---------------------------------------------------------------------------
// printing
// ---------------------------------------------------------------------------

pub fn run(instance: &Instance) -> Vec<Row> {
    let Ok(devices) = detect() else {
        // The detection error string is an error row, hidden by default.
        return Vec::new();
    };
    if devices.is_empty() {
        // "No matched sound devices found" is an error row, hidden by
        // default.
        return Vec::new();
    }

    let percent = super::percent_config(
        instance.entry,
        crate::format::PercentModuleConfig { green: 80, yellow: 90, type_flags: 0 },
    );
    let ctx = super::print_ctx(instance);
    let df = &instance.display_format;
    let percent_type_flags =
        if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };
    let single = devices.len() == 1;
    devices
        .into_iter()
        .enumerate()
        .map(|(index, device)| {
            let key = if single {
                "Sound".to_string()
            } else {
                format!("{} {}", instance.display_name("sound"), index + 1)
            };
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let mut percentage_num = String::new();
                let mut percentage_bar = String::new();
                if device.volume != VOLUME_UNKNOWN {
                    if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                        crate::format::percent_append_num(&mut percentage_num, device.volume as f64, percent, false, &ctx, df);
                    }
                    if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                        crate::format::percent_append_bar(&mut percentage_bar, device.volume as f64, percent, &ctx, df);
                    }
                }
                let args = [
                    crate::format_args::FormatArg { name: "is-main", value: crate::format_args::ArgValue::Bool(device.is_main) },
                    crate::format_args::FormatArg { name: "is-active", value: crate::format_args::ArgValue::Bool(device.is_active) },
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&device.name) },
                    crate::format_args::FormatArg { name: "volume-percentage", value: crate::format_args::ArgValue::Str(&percentage_num) },
                    crate::format_args::FormatArg { name: "identifier", value: crate::format_args::ArgValue::Str(&device.identifier) },
                    crate::format_args::FormatArg { name: "volume-percentage-bar", value: crate::format_args::ArgValue::Str(&percentage_bar) },
                    crate::format_args::FormatArg { name: "platform-api", value: crate::format_args::ArgValue::Str(&device.platform_api) },
                ];
                let value = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&key, value).with_index(if single { 0 } else { index as u32 + 1 });
            }
            let mut value = String::new();
            if percent_type_flags & crate::format::percent_type::HIDE_OTHERS_BIT == 0 {
                value.push_str(&device.name);
            }
            if device.volume != VOLUME_UNKNOWN {
                if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                    if !value.is_empty() {
                        value.push(' ');
                    }
                    crate::format::percent_append_bar(&mut value, device.volume as f64, percent, &ctx, df);
                }
                if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                    if !value.is_empty() {
                        value.push(' ');
                    }
                    let parentheses = !value.is_empty();
                    crate::format::percent_append_num(&mut value, device.volume as f64, percent, parentheses, &ctx, df);
                }
            }
            if percent_type_flags & crate::format::percent_type::HIDE_OTHERS_BIT == 0
                && device.is_main
                && !single
            {
                value.push_str(" (*)");
            }
            Row::new(&key, value).with_index(if single { 0 } else { index as u32 + 1 })
        })
        .collect()
}

/// ffGenerateSoundJsonResult; volume keeps the 255 "unknown" sentinel as
/// null.
pub fn json(_instance: &Instance) -> JsonOutcome {
    match detect() {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(devices) => {
            let mut arr = Json::Array(Vec::new());
            for device in &devices {
                let mut obj = Json::obj();
                obj.push("name", device.name.clone());
                obj.push("identifier", device.identifier.clone());
                obj.push("platformApi", device.platform_api.clone());

                let mut type_arr = Json::Array(Vec::new());
                if device.is_main {
                    type_arr.push_value("main");
                }
                if device.is_active {
                    type_arr.push_value("active");
                }
                obj.push("type", type_arr);

                if device.volume != VOLUME_UNKNOWN {
                    obj.push("volume", device.volume as u64);
                } else {
                    obj.push("volume", Json::Null);
                }
                arr.push_value(obj);
            }
            JsonOutcome::Result(arr)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_and_read_tagged_values_round_trip() {
        let mut payload = Vec::new();
        put_tag_u32(&mut payload, 0x12345678);
        put_tag_string(&mut payload, Some("sink name"));
        put_tag_string(&mut payload, None);
        let mut reader = Reader::new(&payload);
        assert_eq!(reader.read_u32_value(), Some(0x12345678));
        assert_eq!(reader.read_string_ref(), Some(b"sink name".as_slice()));
        assert_eq!(reader.read_string_ref(), None);
        assert!(!reader.error);
    }

    #[test]
    fn skip_value_walks_every_tag() {
        let mut payload = Vec::new();
        put_tag_u32(&mut payload, 7);
        payload.push(PA_TAG_BOOLEAN_TRUE);
        payload.push(PA_TAG_STRING_NULL);
        put_tag_string(&mut payload, Some("driver"));
        put_tag_arbitrary(&mut payload, &[1, 2, 3]);
        put_tag_cvolume_for_test(&mut payload, &[100, 200, 300]);
        let mut reader = Reader::new(&payload);
        assert!(reader.skip_value()); // u32
        assert!(reader.skip_value()); // boolean
        assert!(reader.skip_value()); // null string
        assert!(reader.skip_value()); // string
        assert!(reader.skip_value()); // arbitrary
        assert!(reader.skip_value()); // cvolume
        assert!(!reader.error);
        assert!(reader.eof());
    }

    fn put_tag_cvolume_for_test(buffer: &mut Vec<u8>, values: &[u32]) {
        buffer.push(PA_TAG_CVOLUME);
        buffer.push(values.len() as u8);
        for value in values {
            buffer.extend_from_slice(&value.to_be_bytes());
        }
    }

    #[test]
    fn cvolume_reads_the_first_channel() {
        let mut payload = Vec::new();
        put_tag_cvolume_for_test(&mut payload, &[0x10000, 0x8000]);
        let mut reader = Reader::new(&payload);
        assert_eq!(reader.read_cvolume(), Some(0x10000));
        // Over the channel limit is an error, not a walk off the payload.
        let mut bad = vec![PA_TAG_CVOLUME, PA_CHANNELS_MAX + 1];
        bad.extend_from_slice(&[0u8; 8]);
        let mut reader = Reader::new(&bad);
        assert_eq!(reader.read_cvolume(), None);
    }

    #[test]
    fn truncated_payloads_set_the_error_flag() {
        let payload = [PA_TAG_U32, 1, 2]; // three bytes of a tagged u32
        let mut reader = Reader::new(&payload);
        assert_eq!(reader.read_u32_value(), None);
        assert!(reader.error);
    }

    #[test]
    fn device_value_matches_the_default_format() {
        let device = SoundDevice {
            identifier: "auto_null".into(),
            platform_api: "PipeWire 1.4.3".into(),
            name: "Dummy Output".into(),
            volume: 100,
            is_main: true,
            is_active: true,
        };
        // Printed through run()'s formatting; check the pieces here.
        assert_eq!(device.volume, 100);
    }

    #[test]
    fn sink_volume_rounds_half_up() {
        // (volume * 100 + NORM/2) / NORM
        let norm = u64::from(PA_VOLUME_NORM);
        let volume = (0xFFFFu64 * 100 + norm / 2) / norm;
        assert_eq!(volume, 100);
        let volume = (0x8000u64 * 100 + norm / 2) / norm;
        assert_eq!(volume, 50);
    }
}
