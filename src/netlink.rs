//! Safe netlink multipart dump helper for Linux/Android: one
//! RTM-style request (NLM_F_REQUEST|NLM_F_DUMP) over a rustix socket,
//! replies parsed from raw bytes with bounds-checked little-endian reads.
//! Used by netio (routes), localip (links+addresses) and wifi (nl80211).

#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) struct Message {
    pub msg_type: u16,
    /// Payload bytes after the 16-byte nlmsghdr.
    pub payload: Vec<u8>,
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn le_u16(bytes: &[u8], offset: usize) -> u16 {
    let lo = bytes.get(offset).copied().unwrap_or(0);
    let hi = bytes.get(offset + 1).copied().unwrap_or(0);
    u16::from(lo) | (u16::from(hi) << 8)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn le_u32(bytes: &[u8], offset: usize) -> u32 {
    (0..4).fold(0u32, |acc, i| {
        acc | (u32::from(bytes.get(offset + i).copied().unwrap_or(0)) << (8 * i))
    })
}

/// Little-endian attribute walk shared by the rtnetlink parsers:
/// yields (attr_type, value_bytes) for each well-formed rtattr.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn attrs(payload: &[u8], header_len: usize) -> Vec<(u16, &[u8])> {
    let mut out = Vec::new();
    let mut offset = header_len;
    while offset + 4 <= payload.len() {
        let len = usize::from(le_u16(payload, offset));
        let kind = le_u16(payload, offset + 2);
        if len < 4 || offset + len > payload.len() {
            break;
        }
        out.push((kind, &payload[offset + 4..offset + len]));
        offset += (len + 3) & !3;
    }
    out
}

/// One multipart dump request; collects messages until NLMSG_DONE or a
/// 1s poll timeout, skipping foreign-seq/pid and error messages like the
/// previous hand-rolled loops did.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn dump(
    protocol: Option<rustix::net::Protocol>,
    msg_type: u16,
    payload: &[u8],
) -> Option<Vec<Message>> {
    use rustix::net::netlink::SocketAddrNetlink;
    use rustix::net::{
        AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType,
    };
    let sock = rustix::net::socket_with(
        AddressFamily::NETLINK,
        SocketType::RAW,
        SocketFlags::CLOEXEC,
        protocol,
    )
    .ok()?;
    rustix::net::bind(&sock, &SocketAddrNetlink::new(0, 0)).ok()?;
    let pid = SocketAddrNetlink::try_from(rustix::net::getsockname(&sock).ok()?).ok()?.pid();

    // nlmsghdr: len, type, flags (REQUEST|DUMP), seq 1, pid.
    let mut request = Vec::with_capacity(16 + payload.len());
    request.extend_from_slice(&((16 + payload.len()) as u32).to_le_bytes());
    request.extend_from_slice(&msg_type.to_le_bytes());
    request.extend_from_slice(&0x0301u16.to_le_bytes());
    request.extend_from_slice(&1u32.to_le_bytes());
    request.extend_from_slice(&pid.to_le_bytes());
    request.extend_from_slice(payload);

    let kernel = SocketAddrNetlink::new(0, 0);
    if rustix::net::sendto(&sock, &request, SendFlags::empty(), &kernel).ok()? != request.len() {
        return None;
    }

    let mut messages = Vec::new();
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        let mut fds = [rustix::event::PollFd::new(&sock, rustix::event::PollFlags::IN)];
        let timeout = rustix::time::Timespec { tv_sec: 1, tv_nsec: 0 };
        if !rustix::event::poll(&mut fds, Some(&timeout)).is_ok_and(|n| n > 0) {
            break;
        }
        let (received, _total, _addr) = match rustix::net::recvfrom(&sock, &mut buffer[..], RecvFlags::empty()) {
            Ok(result) => result,
            Err(_) => break,
        };
        let mut offset = 0usize;
        let mut done = false;
        while offset + 16 <= received {
            let len = le_u32(&buffer, offset) as usize;
            let kind = le_u16(&buffer, offset + 4);
            let seq = le_u32(&buffer, offset + 8);
            let msg_pid = le_u32(&buffer, offset + 12);
            if len < 16 || offset + len > received {
                break;
            }
            if seq == 1 && msg_pid == pid {
                if kind == 3 {
                    // NLMSG_DONE
                    done = true;
                    break;
                }
                if kind != 2 {
                    // NLMSG_ERROR is skipped, like the old loops.
                    messages.push(Message {
                        msg_type: kind,
                        payload: buffer[offset + 16..offset + len].to_vec(),
                    });
                }
            }
            offset += (len + 3) & !3;
        }
        if done {
            break;
        }
    }
    Some(messages)
}
