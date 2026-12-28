//! `localip` module: interface addresses via rtnetlink dumps, no spawning.
//! Ported from detection/localip/localip_linux.c with the showType bit
//! gating of modules/localip/localip.c: IPv4 with prefix length and
//! default-route-only are the defaults; MAC/MTU/speed/flags/loop/IPv6/allIps
//! arrive through the JSON config.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
};

/// FFLocalIpType bits.
mod show {
    pub const LOOP: u16 = 1 << 0;
    pub const IPV4: u16 = 1 << 1;
    pub const IPV6: u16 = 1 << 2;
    pub const MAC: u16 = 1 << 3;
    pub const PREFIX_LEN: u16 = 1 << 4;
    pub const MTU: u16 = 1 << 5;
    pub const SPEED: u16 = 1 << 6;
    pub const FLAGS: u16 = 1 << 7;
    pub const COMPACT: u16 = 1 << 10;
    pub const DEFAULT_ROUTE_ONLY: u16 = 1 << 11;
    pub const ALL_IPS: u16 = 1 << 12;
}

/// FFLocalIpIpv4Type scope bits.
mod v4 {
    pub const GLOBAL: u16 = 1 << 0;
    pub const PRIVATE: u16 = 1 << 1;
    pub const LLA: u16 = 1 << 2;
    pub const UNKNOWN: u16 = 1 << 3;
}

/// FFLocalIpIpv6Type bits (dev classification).
mod v6 {
    pub const GUA: u16 = 1 << 0;
    pub const ULA: u16 = 1 << 1;
    pub const LLA: u16 = 1 << 2;
    pub const UNKNOWN: u16 = 1 << 3;
    pub const PREFERRED: u16 = 1 << 4;
    pub const DEPRECATED: u16 = 1 << 5;
    pub const TEMPORARY: u16 = 1 << 6;
    pub const OPTIMISTIC: u16 = 1 << 7;
    pub const DETACHED: u16 = 1 << 8;
    pub const UNUSABLE: u16 = 1 << 9;
    pub const FALLBACK_MASK: u16 = DEPRECATED | TEMPORARY | OPTIMISTIC | DETACHED;
    pub const AUTO: u16 = 0xFFFF;
}

/// Module options, ported from ffInitLocalIpOptions/ffParseLocalIpJsonObject.
pub(crate) struct LocalIpOptions {
    show_type: u16,
    /// FFLocalIpIpv6Type: v6::AUTO for "auto", else the type bits to show.
    ipv6_type: u16,
    name_prefix: String,
}

impl Default for LocalIpOptions {
    fn default() -> Self {
        Self {
            show_type: show::IPV4 | show::PREFIX_LEN | show::DEFAULT_ROUTE_ONLY,
            ipv6_type: v6::AUTO,
            name_prefix: String::new(),
        }
    }
}

impl LocalIpOptions {
    fn from_instance(instance: &Instance) -> Self {
        let Some(entry) = instance.entry else {
            return Self::default();
        };
        let mut options = Self::default();
        // Absent keys leave the default untouched, like upstream's
        // per-key `if (yyjson_get_bool(val))` acting only on present keys.
        let mut bit = |key: &str, bit: u16| {
            let Some(value) = entry.get(key).and_then(crate::jsonc::Value::as_bool) else {
                return;
            };
            if value {
                options.show_type |= bit;
            } else {
                options.show_type &= !bit;
            }
        };
        bit("showIpv4", show::IPV4);
        bit("showMac", show::MAC);
        bit("showLoop", show::LOOP);
        bit("showPrefixLen", show::PREFIX_LEN);
        bit("showMtu", show::MTU);
        bit("showSpeed", show::SPEED);
        bit("showFlags", show::FLAGS);
        bit("compact", show::COMPACT);
        bit("defaultRouteOnly", show::DEFAULT_ROUTE_ONLY);
        bit("showAllIps", show::ALL_IPS);

        // showIpv6 doubles as the ipv6Type setter: a bool toggles the bit
        // with type AUTO, a string selects the type and enables the bit.
        if let Some(enabled) = entry.get("showIpv6").and_then(crate::jsonc::Value::as_bool) {
            options.ipv6_type = v6::AUTO;
            if enabled {
                options.show_type |= show::IPV6;
            } else {
                options.show_type &= !show::IPV6;
            }
        } else if let Some(kind) = entry.get("showIpv6").and_then(crate::jsonc::Value::as_str) {
            let parsed = match kind.to_ascii_lowercase().as_str() {
                "auto" => Some(v6::AUTO),
                "gua" => Some(v6::GUA),
                "ula" => Some(v6::ULA),
                "lla" => Some(v6::LLA),
                "unknown" => Some(v6::UNKNOWN),
                _ => None,
            };
            if let Some(parsed) = parsed {
                options.ipv6_type = parsed;
                options.show_type |= show::IPV6;
            }
        }

        if let Some(prefix) = entry.get("namePrefix").and_then(crate::jsonc::Value::as_str) {
            options.name_prefix = prefix.to_string();
        }
        options
    }
}

pub struct Ipv4AddrEntry {
    pub addr: Ipv4Addr,
    pub prefix_len: i16,
    pub kind: u16,
}

pub struct Ipv6AddrEntry {
    pub addr: Ipv6Addr,
    pub prefix_len: i16,
    pub kind: u16,
}

pub struct LocalIpResult {
    pub name: String,
    pub ipv4: Vec<Ipv4AddrEntry>,
    pub ipv6: Vec<Ipv6AddrEntry>,
    pub mac: String,
    pub flags: Vec<String>,
    /// -1 like upstream when unset; MTU in bytes, speed in Mbps.
    pub mtu: i32,
    pub speed: i32,
    /// FFLocalIpType bits for the route families the interface carries.
    pub default_route: u16,
}

/// /proc/net/if_inet6 entries with their interface name and state flags.
struct IfInet6Entry {
    name: String,
    addr: [u8; 16],
    flags: u32,
}

fn if_inet6_entries() -> &'static Vec<IfInet6Entry> {
    static ENTRIES: OnceLock<Vec<IfInet6Entry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let Some(content) = crate::util::read_file("/proc/net/if_inet6") else {
            return Vec::new();
        };
        let mut entries = Vec::new();
        for line in content.lines() {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() < 6 || fields[0].len() != 32 {
                continue;
            }
            let Ok(value) = u128::from_str_radix(fields[0], 16) else {
                continue;
            };
            let Ok(flags) = u32::from_str_radix(fields[4], 16) else {
                continue;
            };
            entries.push(IfInet6Entry {
                name: fields[5].to_string(),
                addr: value.to_be_bytes(),
                flags,
            });
        }
        entries
    })
}

/// IN6_IS_ADDR_GLOBAL: 2000::/3.
fn is_global(bytes: &[u8; 16]) -> bool {
    bytes[0] & 0xE0 == 0x20
}

/// IN6_IS_ADDR_UNIQUE_LOCAL: fc00::/7.
fn is_unique_local(bytes: &[u8; 16]) -> bool {
    bytes[0] & 0xFE == 0xFC
}

/// IN6_IS_ADDR_LINKLOCAL: fe80::/10.
fn is_link_local(bytes: &[u8; 16]) -> bool {
    bytes[0] == 0xFE && bytes[1] & 0xC0 == 0x80
}

/// getIpv6Type (Linux branch): scope plus the /proc/net/if_inet6 state
/// flags, matching the entry by interface and address.
fn get_ipv6_type(ifname: &str, addr: &[u8; 16]) -> u16 {
    let mut result = if is_global(addr) {
        v6::GUA
    } else if is_unique_local(addr) {
        v6::ULA
    } else if is_link_local(addr) {
        v6::LLA
    } else {
        v6::UNKNOWN
    };
    const IFA_F_TEMPORARY: u32 = 0x01;
    const IFA_F_OPTIMISTIC: u32 = 0x04;
    const IFA_F_DADFAILED: u32 = 0x08;
    const IFA_F_DEPRECATED: u32 = 0x20;
    const IFA_F_TENTATIVE: u32 = 0x40;
    let Some(entry) = if_inet6_entries()
        .iter()
        .find(|entry| entry.name == ifname && entry.addr == *addr)
    else {
        return result;
    };
    if entry.flags & IFA_F_DEPRECATED != 0 {
        result |= v6::DEPRECATED;
    }
    if entry.flags & IFA_F_TEMPORARY != 0 {
        result |= v6::TEMPORARY;
    }
    if entry.flags & IFA_F_OPTIMISTIC != 0 {
        result |= v6::OPTIMISTIC;
    }
    if ((entry.flags & IFA_F_TENTATIVE != 0) && (entry.flags & IFA_F_OPTIMISTIC == 0))
        || (entry.flags & IFA_F_DADFAILED != 0)
    {
        result |= v6::UNUSABLE;
    }
    result
}

/// ipv6Rank: usable non-fallback addresses rank above fallback states.
fn ipv6_rank(kind: u16) -> i32 {
    if kind & v6::FALLBACK_MASK != 0 {
        if kind & v6::GUA != 0 { 4 }
        else if kind & v6::ULA != 0 { 3 }
        else if kind & v6::LLA != 0 { 2 }
        else { 1 }
    } else if kind & v6::PREFERRED != 0 {
        9
    } else if kind & v6::GUA != 0 {
        8
    } else if kind & v6::ULA != 0 {
        7
    } else if kind & v6::LLA != 0 {
        6
    } else {
        5
    }
}

/// ffLocalIpClassifyIpv4.
fn classify_ipv4(bytes: &[u8; 4]) -> u16 {
    if bytes[0] == 10 || (bytes[0] == 172 && (bytes[1] & 0xF0) == 16) || (bytes[0] == 192 && bytes[1] == 168) {
        v4::PRIVATE
    } else if bytes[0] == 169 && bytes[1] == 254 {
        v4::LLA
    } else if bytes[0] == 0 || bytes[0] == 127 || bytes[0] >= 224 || (bytes[0] == 100 && (bytes[1] & 0xC0) == 64) {
        v4::UNKNOWN
    } else {
        v4::GLOBAL
    }
}

fn ipv4_type_name(kind: u16) -> &'static str {
    match kind & 0x000F {
        v4::GLOBAL => "global",
        v4::PRIVATE => "private",
        v4::LLA => "lla",
        _ => "unknown",
    }
}

fn add_ipv6_types(kind: u16, out: &mut Vec<String>) {
    out.push(
        if kind & v6::GUA != 0 { "gua" }
        else if kind & v6::ULA != 0 { "ula" }
        else if kind & v6::LLA != 0 { "lla" }
        else { "unknown" }
        .to_string(),
    );
    for (bit, name) in [
        (v6::PREFERRED, "preferred"),
        (v6::DEPRECATED, "deprecated"),
        (v6::TEMPORARY, "temporary"),
        (v6::OPTIMISTIC, "optimistic"),
        (v6::DETACHED, "detached"),
        (v6::UNUSABLE, "unusable"),
    ] {
        if kind & bit != 0 {
            out.push(name.to_string());
        }
    }
}

fn format_ipv4(entry: &Ipv4AddrEntry, show_type: u16) -> String {
    let mut text = entry.addr.to_string();
    if show_type & show::PREFIX_LEN != 0 && entry.prefix_len >= 0 {
        text.push_str(&format!("/{}", entry.prefix_len));
    }
    text
}

fn format_ipv6(entry: &Ipv6AddrEntry, show_type: u16) -> String {
    let mut text = entry.addr.to_string();
    if show_type & show::PREFIX_LEN != 0 && entry.prefix_len >= 0 {
        text.push_str(&format!("/{}", entry.prefix_len));
    }
    text
}

fn push_ipv4(list: &mut Vec<Ipv4AddrEntry>, octets: &[u8; 4], prefix: u8) {
    list.push(Ipv4AddrEntry {
        addr: Ipv4Addr::new(octets[0], octets[1], octets[2], octets[3]),
        prefix_len: i16::from(prefix),
        kind: classify_ipv4(octets),
    });
}

fn push_ipv6(list: &mut Vec<Ipv6AddrEntry>, ifname: &str, addr: &[u8; 16], prefix: u8) {
    list.push(Ipv6AddrEntry {
        addr: Ipv6Addr::from(*addr),
        prefix_len: i16::from(prefix),
        kind: get_ipv6_type(ifname, addr),
    });
}

/// The NI flag names in upstream's table order, matching IFF_* values.
const NI_FLAGS: &[(u32, &str)] = &[
    (libc::IFF_UP as u32, "UP"),
    (libc::IFF_BROADCAST as u32, "BROADCAST"),
    (libc::IFF_DEBUG as u32, "DEBUG"),
    (libc::IFF_LOOPBACK as u32, "LOOPBACK"),
    (libc::IFF_POINTOPOINT as u32, "POINTOPOINT"),
    (libc::IFF_RUNNING as u32, "RUNNING"),
    (libc::IFF_NOARP as u32, "NOARP"),
    (libc::IFF_PROMISC as u32, "PROMISC"),
    (libc::IFF_ALLMULTI as u32, "ALLMULTI"),
    (libc::IFF_MULTICAST as u32, "MULTICAST"),
    // Linux-only interface flag bits; BSD libc does not define these.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    (libc::IFF_NOTRAILERS as u32, "NOTRAILERS"),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    (libc::IFF_MASTER as u32, "MASTER"),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    (libc::IFF_SLAVE as u32, "SLAVE"),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    (libc::IFF_PORTSEL as u32, "PORTSEL"),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    (libc::IFF_AUTOMEDIA as u32, "AUTOMEDIA"),
    #[cfg(any(target_os = "linux", target_os = "android"))]
    (libc::IFF_DYNAMIC as u32, "DYNAMIC"),
    (0x10000, "LOWER_UP"),
    (0x20000, "DORMANT"),
    (0x40000, "ECHO"),
];

/// ffLocalIpFillNIFlags: comma-joined names of the set flags.
#[cfg(test)]
fn fill_ni_flags(flag: u32) -> String {
    let mut buffer = String::new();
    let mut flag = flag;
    for &(bit, name) in NI_FLAGS {
        if flag == 0 {
            break;
        }
        if flag & bit != 0 {
            if !buffer.is_empty() {
                buffer.push(',');
            }
            buffer.push_str(name);
            flag &= !bit;
        }
    }
    buffer
}

fn ni_flag_list(flag: u32) -> Vec<String> {
    let mut result = Vec::new();
    let mut flag = flag;
    for &(bit, name) in NI_FLAGS {
        if flag == 0 {
            break;
        }
        if flag & bit != 0 {
            result.push(name.to_string());
            flag &= !bit;
        }
    }
    result
}

/// ffDetectLocalIps with the showType gating of the C port.
///Enumeration runs over rtnetlink dumps (GETLINK for identity/MAC/flags,
/// GETADDR per family for addresses), replacing getifaddrs; MTU and speed
/// come from sysfs, replacing the SIOCGIFMTU/ethtool ioctls.
fn detect(options: &LocalIpOptions) -> Result<Vec<LocalIpResult>, &'static str> {
    let show = options.show_type;

    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let route_v4 = if show & show::IPV4 != 0 { super::netio::default_route_ifname().unwrap_or_default() } else { String::new() };
        let route_v6 = if show & show::IPV6 != 0 { super::netio::default_route_ifname_v6().unwrap_or_default() } else { String::new() };
        let (_adapters, results) = detect_linux_netlink(options, show, &route_v4, &route_v6)?;
        return Ok(results);
    }
    #[allow(unreachable_code)]
    Err("getifaddrs(&ifAddrStruct) failed")
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn detect_linux_netlink(
    options: &LocalIpOptions,
    show: u16,
    route_v4: &str,
    route_v6: &str,
) -> Result<(Vec<()>, Vec<LocalIpResult>), &'static str> {
    struct Adapter {
        name: String,
        flags: u32,
        /// First six bytes of IFLA_ADDRESS, zero-padded: tun and other
        /// address-less links print 00:00:00:00:00:00, like upstream's
        /// sockaddr_ll reinterpretation of a non-packet entry.
        mac: [u8; 6],
        mac_valid: bool,
        ipv4: Vec<([u8; 4], u8)>,
        ipv6: Vec<([u8; 16], u8)>,
    }

    // RTM_GETLINK(18) dump; ifinfomsg request payload is all zeros
    // (family AF_UNSPEC, index 0 = all interfaces).
    let links = crate::netlink::dump(None, 18, &[0u8; 16])
        .ok_or("getifaddrs(&ifAddrStruct) failed")?;
    let mut adapters: Vec<Adapter> = Vec::new();
    let mut index_of: Vec<(u32, usize)> = Vec::new();
    for msg in &links {
        if msg.msg_type != 16 {
            continue; // RTM_NEWLINK
        }
        let p = &msg.payload;
        if p.len() < 16 {
            continue;
        }
        let index = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
        let flags = u32::from_le_bytes([p[8], p[9], p[10], p[11]]);
        let mut name = String::new();
        let mut mac = [0u8; 6];
        let mut mac_valid = false;
        for (kind, value) in crate::netlink::attrs(p, 16) {
            match kind {
                3 => name = String::from_utf8_lossy(value).trim_end_matches('\0').to_string(), // IFLA_IFNAME
                1 if value.len() == 6 => {
                    mac.copy_from_slice(value);
                    mac_valid = true;
                }, // IFLA_ADDRESS
                _ => {},
            }
        }
        if name.is_empty() {
            continue;
        }
        // IFF_RUNNING(0x40) gate, like the per-entry getifaddrs filter.
        if flags & 0x40 == 0 {
            continue;
        }
        // IFF_LOOPBACK(0x8) gate.
        if flags & 0x8 != 0 && show & show::LOOP == 0 {
            continue;
        }
        if !options.name_prefix.is_empty() && !name.starts_with(&options.name_prefix) {
            continue;
        }
        if show & show::DEFAULT_ROUTE_ONLY != 0 {
            let is_v4_default = show & show::IPV4 != 0 && route_v4 == name;
            let is_v6_default = show & show::IPV6 != 0 && route_v6 == name;
            if !is_v4_default && !is_v6_default {
                continue;
            }
        }
        index_of.push((index, adapters.len()));
        adapters.push(Adapter { name, flags, mac, mac_valid, ipv4: Vec::new(), ipv6: Vec::new() });
    }

    // RTM_GETADDR(22) dumps per family; replies are RTM_NEWADDR(20) with
    // an 8-byte ifaddrmsg header (family, prefixlen, flags, scope, index).
    for family in [2u8, 10u8] {
        if family == 2 && show & show::IPV4 == 0 {
            continue;
        }
        if family == 10 && show & show::IPV6 == 0 {
            continue;
        }
        let request = [family, 0, 0, 0, 0, 0, 0, 0];
        let Some(messages) = crate::netlink::dump(None, 22, &request) else {
            continue;
        };
        for msg in &messages {
            if msg.msg_type != 20 {
                continue;
            }
            let p = &msg.payload;
            if p.len() < 8 {
                continue;
            }
            let prefix = p[1];
            let index = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
            let Some(slot) = index_of.iter().find(|(i, _)| *i == index).map(|(_, slot)| *slot) else {
                continue;
            };
            let adapter = &mut adapters[slot];
            if family == 2 {
                let mut addr: Option<[u8; 4]> = None;
                let mut local: Option<[u8; 4]> = None;
                for (kind, value) in crate::netlink::attrs(p, 8) {
                    if value.len() < 4 {
                        continue;
                    }
                    match kind {
                        1 => addr = Some([value[0], value[1], value[2], value[3]]),
                        2 => local = Some([value[0], value[1], value[2], value[3]]),
                        _ => {},
                    }
                }
                if let Some(bytes) = local.or(addr) {
                    adapter.ipv4.push((bytes, prefix));
                }
            } else {
                for (kind, value) in crate::netlink::attrs(p, 8) {
                    if kind == 1 && value.len() >= 16 {
                        let mut bytes = [0u8; 16];
                        bytes.copy_from_slice(&value[..16]);
                        adapter.ipv6.push((bytes, prefix));
                    }
                }
            }
        }
    }

    let mut results: Vec<LocalIpResult> = Vec::new();
    for adapter in &adapters {
        if adapter.ipv4.is_empty() && adapter.ipv6.is_empty() && show & show::MAC == 0 {
            continue;
        }

        let mut item = LocalIpResult {
            name: adapter.name.clone(),
            ipv4: Vec::new(),
            ipv6: Vec::new(),
            mac: String::new(),
            flags: Vec::new(),
            mtu: -1,
            speed: -1,
            default_route: 0,
        };

        if show & show::FLAGS != 0 {
            item.flags = ni_flag_list(adapter.flags);
        }

        if show & show::IPV4 != 0 {
            let is_default_route = route_v4 == adapter.name;
            if is_default_route {
                item.default_route |= show::IPV4;
            }
            // DEFAULT_ROUTE_ONLY skips this family's addresses but the
            // remaining sections (v6, MAC) still run, like upstream's goto.
            if !(show & show::DEFAULT_ROUTE_ONLY != 0 && !is_default_route) {
                if show & show::ALL_IPS != 0 {
                    for (addr, prefix) in &adapter.ipv4 {
                        push_ipv4(&mut item.ipv4, addr, *prefix);
                    }
                } else if let Some((addr, prefix)) = adapter.ipv4.first() {
                    // Upstream prefers the route's source address;
                    // /proc/net/route has none, so the first address wins.
                    push_ipv4(&mut item.ipv4, addr, *prefix);
                }
            }
        }

        if show & show::IPV6 != 0 {
            let is_default_route = route_v6 == adapter.name;
            if is_default_route {
                item.default_route |= show::IPV6;
            }
            let collect_v6 = show & show::DEFAULT_ROUTE_ONLY == 0 || is_default_route;
            if collect_v6 {
                if show & show::ALL_IPS != 0 {
                    for (addr, prefix) in &adapter.ipv6 {
                        push_ipv6(&mut item.ipv6, &adapter.name, addr, *prefix);
                    }
                } else {
                    // AUTO is 0xFFFF, so the same scope filter passes all
                    // scopes in AUTO mode; unusable addresses never win.
                    let mut selected = None;
                    let mut best_rank = -1;
                    for (addr, prefix) in &adapter.ipv6 {
                        let kind = get_ipv6_type(&adapter.name, addr);
                        if kind & options.ipv6_type == 0 || kind & v6::UNUSABLE != 0 {
                            continue;
                        }
                        let rank = ipv6_rank(kind);
                        if rank > best_rank {
                            selected = Some((*addr, *prefix));
                            best_rank = rank;
                        }
                    }
                    if let Some((addr, prefix)) = selected {
                        push_ipv6(&mut item.ipv6, &adapter.name, &addr, prefix);
                    }
                }
            }
        }

        if show & show::MAC != 0 && adapter.mac_valid {
            let m = &adapter.mac;
            item.mac = format!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5]);
        }

        results.push(item);
    }

    // MTU and speed from sysfs (the ethtool ioctl reads the same values).
    if show & (show::MTU | show::SPEED) != 0 {
        for iface in &mut results {
            let dir = std::path::Path::new("/sys/class/net").join(&iface.name);
            if show & show::MTU != 0
                && let Some(mtu) = crate::util::read_trimmed_in(&dir, "mtu").and_then(|v| v.parse().ok())
            {
                iface.mtu = mtu;
            }
            if show & show::SPEED != 0
                && let Some(speed) = crate::util::read_trimmed_in(&dir, "speed").and_then(|v| v.parse().ok())
            {
                iface.speed = speed;
            }
        }
    }

    Ok((Vec::new(), results))
}

/// appendSpeed: Tbps/Gbps through ffStrbufAppendDouble with the
/// display.fraction options (DEFAULT strips the trailing zero, so 2.5
/// Gbps never prints "2.50"), Mbps as the raw integer.
fn append_speed(speed: i32, buffer: &mut String, df: &crate::format::DisplayFormat) {
    if speed >= 1_000_000 {
        crate::format::fraction_append_num(buffer, speed as f64 / 1e6, df);
        buffer.push_str(" Tbps");
    } else if speed >= 1000 {
        crate::format::fraction_append_num(buffer, speed as f64 / 1e3, df);
        buffer.push_str(" Gbps");
    } else {
        buffer.push_str(&format!("{speed} Mbps"));
    }
}

/// printIp: addresses, " (mac)", " [Speed X / MTU Y]", " <flags>", " *".
fn print_ip(
    ip: &LocalIpResult,
    show_type: u16,
    mark_default_route: bool,
    df: &crate::format::DisplayFormat,
) -> String {
    let mut buffer = String::new();
    let ipv4: Vec<String> = ip.ipv4.iter().map(|entry| format_ipv4(entry, show_type)).collect();
    if !ipv4.is_empty() {
        buffer.push_str(&ipv4.join(","));
    }
    let ipv6: Vec<String> = ip.ipv6.iter().map(|entry| format_ipv6(entry, show_type)).collect();
    if !ipv6.is_empty() {
        if !buffer.is_empty() {
            buffer.push(' ');
        }
        buffer.push_str(&ipv6.join(","));
    }
    if !ip.mac.is_empty() {
        if !buffer.is_empty() {
            buffer.push_str(&format!(" ({})", ip.mac));
        } else {
            buffer.push_str(&ip.mac);
        }
    }
    if ip.mtu > 0 || ip.speed > 0 {
        let flag = !buffer.is_empty();
        if flag {
            buffer.push_str(" [");
        }
        if ip.speed > 0 {
            if ip.mtu > 0 {
                buffer.push_str("Speed ");
            }
            append_speed(ip.speed, &mut buffer, df);
            if ip.mtu > 0 {
                buffer.push_str(" / MTU ");
            }
        }
        if ip.mtu > 0 {
            buffer.push_str(&format!("{}", ip.mtu));
        }
        if flag {
            buffer.push(']');
        }
    }
    if !ip.flags.is_empty() {
        let flag = !buffer.is_empty();
        if flag {
            buffer.push_str(" <");
        }
        buffer.push_str(&ip.flags.join(","));
        if flag {
            buffer.push('>');
        }
    }
    if mark_default_route && ip.default_route != 0 {
        buffer.push_str(" *");
    }
    buffer
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let options = LocalIpOptions::from_instance(instance);
    let show = options.show_type;
    let Ok(mut results) = detect(&options) else {
        return Vec::new();
    };
    if results.is_empty() {
        // "Failed to detect any IPs" is hidden by default.
        return Vec::new();
    }
    results.sort_by(|a, b| a.name.cmp(&b.name));

    if show & show::COMPACT != 0 {
        let joined = results
            .iter()
            .map(|ip| print_ip(ip, show, false, &instance.display_format))
            .collect::<Vec<_>>()
            .join(" - ");
        return vec![Row::new(instance.display_name("localip"), joined)];
    }

    results
        .iter()
        .enumerate()
        .map(|(index, ip)| {
            let name = if ip.name.is_empty() {
                format!("unknown {}", index + 1)
            } else {
                ip.name.clone()
            };
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let mut speed = String::new();
                if ip.speed > 0 {
                    append_speed(ip.speed, &mut speed, &instance.display_format);
                }
                let mut default_route = String::new();
                if ip.default_route & show::IPV4 != 0 {
                    default_route.push_str("ipv4");
                }
                if ip.default_route & show::IPV6 != 0 {
                    if !default_route.is_empty() {
                        default_route.push(',');
                    }
                    default_route.push_str("ipv6");
                }
                let ipv4_list: Vec<String> =
                    ip.ipv4.iter().map(|entry| format_ipv4(entry, show)).collect();
                let ipv6_list: Vec<String> =
                    ip.ipv6.iter().map(|entry| format_ipv6(entry, show)).collect();
                let args = [
                    crate::format_args::FormatArg { name: "ipv4", value: crate::format_args::ArgValue::List(&ipv4_list) },
                    crate::format_args::FormatArg { name: "ipv6", value: crate::format_args::ArgValue::List(&ipv6_list) },
                    crate::format_args::FormatArg { name: "mac", value: crate::format_args::ArgValue::Str(&ip.mac) },
                    crate::format_args::FormatArg { name: "ifname", value: crate::format_args::ArgValue::Str(&name) },
                    crate::format_args::FormatArg { name: "is-default-route", value: crate::format_args::ArgValue::Str(&default_route) },
                    crate::format_args::FormatArg { name: "mtu", value: crate::format_args::ArgValue::Int(ip.mtu) },
                    crate::format_args::FormatArg { name: "speed", value: crate::format_args::ArgValue::Str(&speed) },
                    crate::format_args::FormatArg { name: "flags", value: crate::format_args::ArgValue::List(&ip.flags) },
                ];
                let value = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&format!("{} ({name})", instance.display_name("localip")), value)
                    .with_key_args(vec![
                        crate::modules::RowKeyArg::uint("index", crate::modules::numbered_index(index, results.len())),
                        crate::modules::RowKeyArg::text("ifname", ip.name.clone()),
                        crate::modules::RowKeyArg::text("mac", ip.mac.clone()),
                    ]);
            }
            let mark_default = show & show::DEFAULT_ROUTE_ONLY == 0;
            Row::new(
                &format!("{} ({name})", instance.display_name("localip")),
                print_ip(ip, show, mark_default, &instance.display_format),
            )
            .with_key_args(vec![
                crate::modules::RowKeyArg::uint("index", crate::modules::numbered_index(index, results.len())),
                crate::modules::RowKeyArg::text("ifname", ip.name.clone()),
                crate::modules::RowKeyArg::text("mac", ip.mac.clone()),
            ])
        })
        .collect()
}

/// ffGenerateLocalIpJsonResult: fields gated by the showType bits.
pub fn json(instance: &Instance) -> JsonOutcome {
    let options = LocalIpOptions::from_instance(instance);
    let show = options.show_type;
    match detect(&options) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(results) => {
            let mut arr = Json::Array(Vec::new());
            for ip in &results {
                let mut obj = Json::obj();
                obj.push("name", ip.name.clone());
                if show & (show::IPV4 | show::IPV6) != 0 {
                    let mut default_route = Json::obj();
                    if show & show::IPV4 != 0 {
                        default_route.push("ipv4", ip.default_route & show::IPV4 != 0);
                    }
                    if show & show::IPV6 != 0 {
                        default_route.push("ipv6", ip.default_route & show::IPV6 != 0);
                    }
                    obj.push("defaultRoute", default_route);
                }
                if show & show::IPV4 != 0 {
                    let mut list = Json::Array(Vec::new());
                    for entry in &ip.ipv4 {
                        let mut item = Json::obj();
                        item.push("addr", entry.addr.to_string());
                        if show & show::PREFIX_LEN != 0 {
                            item.push("prefixLen", Json::I64(i64::from(entry.prefix_len)));
                        }
                        let mut types = Json::Array(Vec::new());
                        types.push_value(Json::Str(ipv4_type_name(entry.kind).to_string()));
                        item.push("type", types);
                        list.push_value(item);
                    }
                    obj.push("ipv4", list);
                }
                if show & show::IPV6 != 0 {
                    let mut list = Json::Array(Vec::new());
                    for entry in &ip.ipv6 {
                        let mut item = Json::obj();
                        item.push("addr", entry.addr.to_string());
                        if show & show::PREFIX_LEN != 0 {
                            item.push("prefixLen", Json::I64(i64::from(entry.prefix_len)));
                        }
                        let mut names = Vec::new();
                        add_ipv6_types(entry.kind, &mut names);
                        let mut types = Json::Array(Vec::new());
                        for name in names {
                            types.push_value(Json::Str(name));
                        }
                        item.push("type", types);
                        list.push_value(item);
                    }
                    obj.push("ipv6", list);
                }
                if show & show::MAC != 0 {
                    obj.push("mac", ip.mac.clone());
                }
                if show & show::MTU != 0 {
                    obj.push("mtu", Json::I64(ip.mtu as i64));
                }
                if show & show::SPEED != 0 {
                    obj.push("speed", Json::I64(ip.speed as i64));
                }
                if show & show::FLAGS != 0 {
                    let mut flags = Json::Array(Vec::new());
                    for flag in &ip.flags {
                        flags.push_value(Json::Str(flag.clone()));
                    }
                    obj.push("flags", flags);
                }
                arr.push_value(obj);
            }
            JsonOutcome::Result(arr)
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_route_parses_procfs_format() {
        // 00000000 destination marks the default route; first field is iface
        let line = "enp3s0\t00000000\tC0A812FE\t0003\t0\t0\t0\t00000000\t0\t\t0";
        let mut fields = line.split_whitespace();
        let (iface, destination, _) = (fields.next(), fields.next(), fields.next());
        assert_eq!(destination, Some("00000000"));
        assert_eq!(iface, Some("enp3s0"));
    }

    #[test]
    fn ni_flags_join_in_table_order() {
        assert_eq!(
            super::fill_ni_flags(libc::IFF_UP as u32 | libc::IFF_RUNNING as u32 | 0x10000),
            "UP,RUNNING,LOWER_UP"
        );
    }

    #[test]
    fn ipv6_types_classify_prefixes() {
        // Addresses absent from /proc/net/if_inet6 keep only their scope.
        assert_eq!(super::get_ipv6_type("nonexistent0", &super::Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1).octets()), super::v6::GUA);
        assert_eq!(super::get_ipv6_type("nonexistent0", &super::Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 1).octets()), super::v6::ULA);
        assert_eq!(super::get_ipv6_type("nonexistent0", &super::Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1).octets()), super::v6::LLA);
        assert_eq!(super::get_ipv6_type("nonexistent0", &super::Ipv6Addr::new(0, 0, 0, 0, 0, 0, 0, 1).octets()), super::v6::UNKNOWN);
        assert!(super::ipv6_rank(super::v6::GUA) > super::ipv6_rank(super::v6::ULA | super::v6::DEPRECATED));
        assert!(super::ipv6_rank(super::v6::PREFERRED | super::v6::GUA) > super::ipv6_rank(super::v6::GUA));
    }

    #[test]
    fn formats_speed_units() {
        let df = Default::default();
        let mut buffer = String::new();
        super::append_speed(100, &mut buffer, &df);
        assert_eq!(buffer, "100 Mbps");
        buffer.clear();
        super::append_speed(2500, &mut buffer, &df);
        // DEFAULT strips the trailing zero: "2.5", not "2.50".
        assert_eq!(buffer, "2.5 Gbps");
        buffer.clear();
        super::append_speed(2_000_000, &mut buffer, &df);
        assert_eq!(buffer, "2 Tbps");
        let always = crate::format::DisplayFormat {
            fraction_trailing_zeros: crate::format::FractionTrailingZeros::Always,
            ..Default::default()
        };
        buffer.clear();
        super::append_speed(2500, &mut buffer, &always);
        assert_eq!(buffer, "2.50 Gbps");
    }
}
