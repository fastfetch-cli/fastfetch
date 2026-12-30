//! `users` module: logged-in users, ported from users_linux.c. utmpx runs
//! first (USER_PROCESS entries; a newer login of the same user replaces the
//! older one); when utmp found nobody, the systemd files under /run/systemd
//! are queried instead (Debian-family systems stopped updating utmp).

// utmpx's `ut_addr_v6` and `ut_user` are Linux/glibc extensions; BSD libc
// uses different field names, so the utmp path is Linux-only.
#[cfg(target_os = "linux")]
use std::net::{Ipv4Addr, Ipv6Addr};

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

struct User {
    name: String,
    host: String,
    session_name: String,
    client_ip: String,
    login_time_ms: u64,
}

/// NUL-padded fixed-size char array field from a utmp record.
#[cfg(target_os = "linux")]
fn c_array_str(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// detectByUtmp: USER_PROCESS entries from the utmp file; a newer login
/// of the same user replaces the older one. The file is parsed manually
/// (record layout from libc::utmpx field offsets, which are arch-correct),
/// replacing getutxent's static-buffer iteration.
#[cfg(target_os = "linux")]
fn detect_by_utmp() -> Vec<User> {
    let mut users: Vec<User> = Vec::new();
    let Ok(content) = std::fs::read("/var/run/utmp") else {
        return users;
    };
    let record = std::mem::size_of::<libc::utmpx>();
    if record == 0 {
        return users;
    }
    fn field(rec: &[u8], offset: usize, len: usize) -> &[u8] {
        rec.get(offset..offset + len).unwrap_or(&[])
    }
    let read_i16 = |rec: &[u8], offset: usize| -> i16 {
        let b = field(rec, offset, 2);
        i16::from_le_bytes([b.first().copied().unwrap_or(0), b.get(1).copied().unwrap_or(0)])
    };
    for rec in content.chunks(record) {
        if rec.len() < record {
            break;
        }
        if read_i16(rec, std::mem::offset_of!(libc::utmpx, ut_type)) != libc::USER_PROCESS {
            continue;
        }
        // The utmp file format stores ut_tv as 32-bit sec+usec (glibc
        // converts to utmpx's timeval in getutxent); reading 64-bit
        // fields here would fold tv_usec into tv_sec.
        let tv_off = std::mem::offset_of!(libc::utmpx, ut_tv);
        let read_u32 = |offset: usize| -> u32 {
            let b = field(rec, offset, 4);
            u32::from_le_bytes([b.first().copied().unwrap_or(0), b.get(1).copied().unwrap_or(0), b.get(2).copied().unwrap_or(0), b.get(3).copied().unwrap_or(0)])
        };
        let tv_sec = i64::from(read_u32(tv_off));
        let tv_usec = i64::from(read_u32(tv_off + 4));
        let name = c_array_str(field(rec, std::mem::offset_of!(libc::utmpx, ut_user), 32));
        let host = c_array_str(field(rec, std::mem::offset_of!(libc::utmpx, ut_host), 256));
        let line = c_array_str(field(rec, std::mem::offset_of!(libc::utmpx, ut_line), 32));
        let addr_off = std::mem::offset_of!(libc::utmpx, ut_addr_v6);
        let mut addr_v6 = [0i32; 4];
        let (words, _remainder) = field(rec, addr_off, 16).as_chunks::<4>();
        for (slot, word) in addr_v6.iter_mut().zip(words.iter()) {
            *slot = i32::from_le_bytes(*word);
        }
        let login_time_ms = (tv_sec.max(0) as u64) * 1000 + (tv_usec.max(0) as u64) / 1000;
        if let Some(user) = users.iter_mut().find(|user| user.name == name) {
            if login_time_ms > user.login_time_ms {
                user.host = host;
                user.session_name = line;
                fill_utmp_ip(user, &addr_v6);
                user.login_time_ms = login_time_ms;
            }
        } else {
            let mut user = User { name, host, session_name: line, client_ip: String::new(), login_time_ms };
            fill_utmp_ip(&mut user, &addr_v6);
            users.push(user);
        }
    }
    users
}

/// Android/bionic and the BSDs have no compatible utmp file layout here,
/// so there are no sessions to enumerate. The /run/systemd fallback is
/// Linux-specific too, so those targets print nothing for this module.
#[cfg(not(target_os = "linux"))]
fn detect_by_utmp() -> Vec<User> {
    Vec::new()
}

/// fillUtmpIpAddr: ut_addr_v6 as IPv6 when bytes 1..4 are set, else IPv4
/// when the first byte is set. The string forms match inet_ntop (Rust's
/// Ipv6Addr Display is the RFC 5952 compressed form).
#[cfg(target_os = "linux")]
fn fill_utmp_ip(user: &mut User, addr_v6: &[i32; 4]) {
    // ut_addr_v6 is an int32[4] that inet_ntop reads as raw bytes: the IPv4
    // address is the little-endian byte image of the first int32.
    let addr_bytes = addr_v6[0].to_le_bytes();
    let is_ipv6 = addr_v6[1..4].iter().any(|&b| b != 0);
    if is_ipv6 {
        let mut octets = [0u8; 16];
        octets[..4].copy_from_slice(&addr_bytes);
        // Remaining words keep their in-memory (little-endian) image too.
        for (i, word) in addr_v6.iter().enumerate().skip(1) {
            octets[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        user.client_ip = Ipv6Addr::from(octets).to_string();
    } else if addr_v6[0] != 0 {
        let [a, b, c, d] = addr_bytes;
        user.client_ip = Ipv4Addr::new(a, b, c, d).to_string();
    }
}

/// NAME=, STATE= and REALTIME= out of one /run/systemd/users/<uid> file.
fn detect_user(path: &std::path::Path) -> Option<User> {
    let content = util::read_file(path.to_str()?)?;
    let mut name = None;
    let mut active = false;
    let mut realtime = String::new();
    for (key, value) in util::parse_kv(&content) {
        match key {
            "NAME" => name = Some(value.to_string()),
            "STATE" => active = value == "active",
            "REALTIME" => realtime = value.to_string(),
            _ => {},
        }
    }
    if !active {
        return None;
    }
    // REALTIME= is in microseconds; the ms value drops the last 3 digits.
    let login_time_ms: u64 = realtime
        .get(..realtime.len().saturating_sub(3))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Some(User {
        name: name?,
        host: String::new(),
        session_name: String::new(),
        client_ip: String::new(),
        login_time_ms,
    })
}

/// The session's host and TTY from /run/systemd/sessions/<session>.
fn fill_session(user: &mut User, session_path: &std::path::Path) {
    let Some(path) = session_path.to_str() else {
        return;
    };
    let Some(content) = util::read_file(path) else {
        return;
    };
    let mut remote_host = String::new();
    let mut tty = String::new();
    let mut service = String::new();
    let mut realtime = String::new();
    for (key, value) in util::parse_kv(&content) {
        match key {
            "REMOTE_HOST" => remote_host = value.to_string(),
            "TTY" => tty = value.to_string(),
            "SERVICE" => service = value.to_string(),
            "REALTIME" => realtime = value.to_string(),
            _ => {},
        }
    }
    if service == "systemd-user" {
        return;
    }
    if !realtime.is_empty() {
        user.login_time_ms = realtime
            .get(..realtime.len().saturating_sub(3))
            .and_then(|s| s.parse().ok())
            .unwrap_or(user.login_time_ms);
    }
    if remote_host.is_empty() {
        user.host = "localhost".to_string();
    } else {
        user.host = remote_host.trim_start_matches('[').trim_end_matches(']').to_string();
    }
    user.session_name = if tty.is_empty() { service } else { tty };
}

/// %F %T of the login time, like ffTimeToShortStr.
fn login_time_str(msec: u64) -> String {
    crate::util::time_to_short_str(msec)
}

fn detect() -> Option<Vec<User>> {
    let mut users = detect_by_utmp();
    if !users.is_empty() {
        return Some(users);
    }

    let Ok(entries) = std::fs::read_dir("/run/systemd/users") else {
        return Some(users);
    };
    for entry in entries.flatten() {
        // Only regular files; every uid file is one user.
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if let Some(mut user) = detect_user(&entry.path()) {
            // One session file carries the host of the first session whose
            // service isn't systemd-user.
            if let Ok(sessions) = std::fs::read_dir("/run/systemd/sessions") {
                for session in sessions.flatten() {
                    fill_session(&mut user, &session.path());
                    if !user.host.is_empty() {
                        break;
                    }
                }
            }
            users.push(user);
        }
    }
    Some(users)
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let Some(users) = detect() else {
        return Vec::new();
    };
    if users.is_empty() {
        // "Unable to detect any users" is an error row, hidden by default.
        return Vec::new();
    }

    users
        .iter()
        .enumerate()
        .map(|(index, user)| {
            let index = if users.len() == 1 { 0 } else { index + 1 };
            let key = if index == 0 {
                "Users".to_string()
            } else {
                format!("{} {index}", instance.display_name("users"))
            };
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let duration = now.saturating_sub(user.login_time_ms);
                let milliseconds = (duration % 1000) as u32;
                let duration = duration / 1000;
                let seconds = (duration % 60) as u32;
                let duration = duration / 60;
                let minutes = (duration % 60) as u32;
                let duration = duration / 60;
                let hours = (duration % 24) as u32;
                let days = (duration / 24) as u32;
                let age = util::time_get_age(user.login_time_ms, now);
                let login_time = login_time_str(user.login_time_ms);
                let args = [
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&user.name) },
                    crate::format_args::FormatArg { name: "host-name", value: crate::format_args::ArgValue::Str(&user.host) },
                    crate::format_args::FormatArg { name: "session-name", value: crate::format_args::ArgValue::Str(&user.session_name) },
                    crate::format_args::FormatArg { name: "client-ip", value: crate::format_args::ArgValue::Str(&user.client_ip) },
                    crate::format_args::FormatArg { name: "login-time", value: crate::format_args::ArgValue::Str(&login_time) },
                    crate::format_args::FormatArg { name: "days", value: crate::format_args::ArgValue::UInt(days) },
                    crate::format_args::FormatArg { name: "hours", value: crate::format_args::ArgValue::UInt(hours) },
                    crate::format_args::FormatArg { name: "minutes", value: crate::format_args::ArgValue::UInt(minutes) },
                    crate::format_args::FormatArg { name: "seconds", value: crate::format_args::ArgValue::UInt(seconds) },
                    crate::format_args::FormatArg { name: "milliseconds", value: crate::format_args::ArgValue::UInt(milliseconds) },
                    crate::format_args::FormatArg { name: "years", value: crate::format_args::ArgValue::UInt(age.years) },
                    crate::format_args::FormatArg { name: "days-of-year", value: crate::format_args::ArgValue::UInt(age.days_of_year) },
                    crate::format_args::FormatArg { name: "years-fraction", value: crate::format_args::ArgValue::Double(age.years_fraction) },
                ];
                let value = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&key, value).with_index(index as u32);
            }
            let mut value = user.name.clone();
            if !user.host.is_empty() {
                value.push_str(&format!("@{}", user.host));
            }
            if user.login_time_ms > 0 {
                value.push_str(&format!(" - login time {}", login_time_str(user.login_time_ms)));
            }
            Row::new(&key, value).with_index(index as u32)
        })
        .collect()
}

/// ffGenerateUsersJsonResult.
pub fn json(_instance: &Instance) -> JsonOutcome {
    let Ok(users) = detect().ok_or("opendir(\"/run/systemd/users/\") failed") else {
        return JsonOutcome::Error("opendir(\"/run/systemd/users/\") failed".to_string());
    };
    let mut arr = Json::Array(Vec::new());
    for user in &users {
        let mut obj = Json::obj();
        obj.push("name", user.name.clone());
        obj.push("hostName", user.host.clone());
        obj.push("sessionName", user.session_name.clone());
        obj.push("clientIp", user.client_ip.clone());
        if user.login_time_ms > 0 {
            obj.push("loginTime", util::time_to_full_str(user.login_time_ms));
        } else {
            obj.push("loginTime", Json::Null);
        }
        arr.push_value(obj);
    }
    JsonOutcome::Result(arr)
}

#[cfg(test)]
mod tests {
    #[test]
    fn trims_microsecond_suffix_from_realtime() {
        // REALTIME= is in microseconds; the port drops the last 3 digits.
        let realtime = "1700000000123456";
        let msec: u64 = realtime
            .get(..realtime.len().saturating_sub(3))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        assert_eq!(msec, 1700000000123);
    }
}
