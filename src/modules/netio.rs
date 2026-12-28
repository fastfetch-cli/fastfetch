//! `netio` module: rx/tx rates of the default-route interface, ported from
//! netio_linux.c and netif_linux.c. Counters come from /sys/class/net, the
//! default route is found by dumping the kernel's IPv4 route table over a
//! netlink socket (lowest metric wins), and the rate is the byte delta over
//! the 250ms sample window.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

const WAIT_MS: u64 = 250;

/// One interface's counters, in the field order the rate loop walks.
#[derive(Clone)]
struct NetIoSample {
    name: String,
    /// Only rendered when defaultRouteOnly is off; the default config keeps
    /// it set but unused.
    #[allow(dead_code)]
    default_route: bool,
    rx_bytes: u64,
    tx_bytes: u64,
    rx_packets: u64,
    tx_packets: u64,
    rx_errors: u64,
    tx_errors: u64,
    rx_dropped: u64,
    tx_dropped: u64,
}

/// The default-route cache, upstream's ffCacheGet entry — the only cache
/// ffCacheInvalidateAll registers, so the watch loop's per-round
/// re-detection reduces to dropping this.
static ROUTE_CACHE: Mutex<Option<Option<String>>> = Mutex::new(None);

/// ffNetifGetDefaultRouteImplV4: dump AF_INET routes over netlink and keep
/// the lowest-metric default route's interface.
pub(crate) fn default_route_ifname() -> Option<String> {
    let mut route = ROUTE_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if route.is_none() {
        *route = Some(default_route_ifname_impl());
    }
    route.clone().flatten()
}

static ROUTE6_CACHE: Mutex<Option<Option<String>>> = Mutex::new(None);

/// ffNetifGetDefaultRouteImplV6: lowest-metric main-table IPv6 default route.
pub(crate) fn default_route_ifname_v6() -> Option<String> {
    let mut route = ROUTE6_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if route.is_none() {
        *route = Some(default_route_ifname_v6_impl());
    }
    route.clone().flatten()
}

/// ffCacheInvalidateAll: the default-route entries are its only
/// registrants, so the watch loop's per-round re-detection reduces to
/// dropping this cache.
pub(crate) fn invalidate_route_cache() {
    *ROUTE_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    *ROUTE6_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

#[cfg(target_os = "linux")]
fn ifindex_to_name(best_ifindex: u32) -> Option<String> {
    for entry in std::fs::read_dir("/sys/class/net").ok()?.flatten() {
        let idx = util::read_trimmed_in(&entry.path(), "ifindex")
            .and_then(|v| v.parse::<u32>().ok());
        if idx == Some(best_ifindex) {
            return Some(entry.file_name().to_string_lossy().into_owned());
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn route_dump(family: u8) -> Option<Vec<crate::netlink::Message>> {
    // rtmsg: family, dst_len 0, src_len 0, tos 0, table MAIN(254),
    // protocol 0, scope UNIVERSE(0), type UNSPEC(0); RTA_TABLE = MAIN.
    let mut payload = vec![family, 0, 0, 0, 254, 0, 0, 0, 0, 0, 0, 0];
    payload.extend_from_slice(&8u16.to_le_bytes());
    payload.extend_from_slice(&15u16.to_le_bytes());
    payload.extend_from_slice(&254u32.to_le_bytes());
    crate::netlink::dump(None, 26, &payload)
}

#[cfg(target_os = "linux")]
fn default_route_ifname_impl() -> Option<String> {
    let messages = route_dump(2)?;
    let mut min_metric = u32::MAX;
    let mut best_ifindex = 0u32;
    for msg in &messages {
        if msg.msg_type != 24 {
            continue;
        }
        let p = &msg.payload;
        if p.len() < 12 {
            continue;
        }
        // rtm_family AF_INET(2), dst_len 0, scope != HOST(1),
        // type == RTN_UNICAST(1).
        if p[0] != 2 || p[1] != 0 || p[6] == 1 || p[7] != 1 {
            continue;
        }
        let mut ifindex = 0u32;
        let mut metric = 0u32;
        let mut table = u32::from(p[4]);
        let mut skip_route = false;
        for (kind, value) in crate::netlink::attrs(p, 12) {
            if value.len() < 4 {
                continue;
            }
            let data = u32::from_le_bytes([value[0], value[1], value[2], value[3]]);
            match kind {
                1 => {
                    if data != 0 {
                        skip_route = true; // unexpected non-zero RTA_DST
                    }
                },
                4 => ifindex = data, // RTA_OIF
                5 => {
                    if data == 0 {
                        skip_route = true;
                    }
                }, // RTA_GATEWAY
                6 => metric = data,  // RTA_PRIORITY
                15 => table = data,  // RTA_TABLE
                _ => {},
            }
        }
        if table != 254 || skip_route || ifindex == 0 || metric >= min_metric {
            continue;
        }
        min_metric = metric;
        best_ifindex = ifindex;
    }
    if min_metric == u32::MAX || best_ifindex == 0 {
        return None;
    }
    ifindex_to_name(best_ifindex)
}

#[cfg(target_os = "linux")]
fn default_route_ifname_v6_impl() -> Option<String> {
    let messages = route_dump(10)?;
    let mut min_metric = u32::MAX;
    let mut best_ifindex = 0u32;
    for msg in &messages {
        if msg.msg_type != 24 {
            continue;
        }
        let p = &msg.payload;
        if p.len() < 12 {
            continue;
        }
        if p[0] != 10 || p[1] != 0 || p[6] == 1 || p[7] != 1 {
            continue;
        }
        let mut ifindex = 0u32;
        let mut metric = 0u32;
        let mut table = u32::from(p[4]);
        let mut skip_route = false;
        for (kind, value) in crate::netlink::attrs(p, 12) {
            match kind {
                1 if value.len() >= 16 && value[..16].iter().any(|b| *b != 0) => {
                    skip_route = true;
                },
                4 if value.len() >= 4 => {
                    ifindex = u32::from_le_bytes([value[0], value[1], value[2], value[3]]);
                },
                5 if value.len() >= 16 && value[..16].iter().all(|b| *b == 0) => {
                    skip_route = true;
                },
                6 if value.len() >= 4 => {
                    metric = u32::from_le_bytes([value[0], value[1], value[2], value[3]]);
                },
                15 if value.len() >= 4 => {
                    table = u32::from_le_bytes([value[0], value[1], value[2], value[3]]);
                },
                _ => {},
            }
        }
        if table != 254 || skip_route || ifindex == 0 || metric >= min_metric {
            continue;
        }
        min_metric = metric;
        best_ifindex = ifindex;
    }
    if min_metric == u32::MAX || best_ifindex == 0 {
        return None;
    }
    ifindex_to_name(best_ifindex)
}

/// BSD compile-coverage fallback: Linux netlink route tables and /sys/class/net
/// do not exist here, so there is no default-route interface to report.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn default_route_ifname_impl() -> Option<String> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn default_route_ifname_v6_impl() -> Option<String> {
    None
}

/// Android/bionic fallback: read the IPv4 default route from /proc/net/route
/// instead (destination and mask 00000000; lowest metric wins, like the
/// netlink path). On-link default routes with a zero gateway are accepted
/// too; Android's mobile interfaces commonly use them.
#[cfg(target_os = "android")]
fn default_route_ifname_v6_impl() -> Option<String> {
    let content = std::fs::read_to_string("/proc/net/ipv6_route").ok()?;
    let mut best: Option<(u32, String)> = None;
    for line in content.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10
            || fields[0] != "00000000000000000000000000000000"
            || fields[1] != "00"
        {
            continue;
        }
        let metric = u32::from_str_radix(fields[5], 16).unwrap_or(u32::MAX);
        if best.as_ref().is_none_or(|(best_metric, _)| metric < *best_metric) {
            best = Some((metric, fields[9].to_string()));
        }
    }
    best.map(|(_, device)| device)
}

#[cfg(target_os = "android")]
fn default_route_ifname_impl() -> Option<String> {
    let content = std::fs::read_to_string("/proc/net/route").ok()?;
    let mut best_metric = u32::MAX;
    let mut best_ifname: Option<String> = None;
    for line in content.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 8 || fields[1] != "00000000" || fields[7] != "00000000" {
            continue;
        }
        let metric = fields[6].parse::<u32>().unwrap_or(u32::MAX);
        if metric < best_metric {
            best_metric = metric;
            best_ifname = Some(fields[0].to_string());
        }
    }
    best_ifname
}

fn read_u64(dir: &std::path::Path, file: &str) -> u64 {
    util::read_trimmed_in(dir, file).and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn get_data(net_dir: &std::path::Path, if_name: &str, default_route: bool) -> Option<NetIoSample> {
    let dir = net_dir.join(if_name);
    let operstate = util::read_trimmed_in(&dir, "operstate")?;
    // 'u' matches both "up" and "unknown"
    if !operstate.starts_with('u') {
        return None;
    }
    Some(NetIoSample {
        name: if_name.to_string(),
        default_route,
        rx_bytes: read_u64(&dir, "statistics/rx_bytes"),
        tx_bytes: read_u64(&dir, "statistics/tx_bytes"),
        rx_packets: read_u64(&dir, "statistics/rx_packets"),
        tx_packets: read_u64(&dir, "statistics/tx_packets"),
        rx_errors: read_u64(&dir, "statistics/rx_errors"),
        tx_errors: read_u64(&dir, "statistics/tx_errors"),
        rx_dropped: read_u64(&dir, "statistics/rx_dropped"),
        tx_dropped: read_u64(&dir, "statistics/tx_dropped"),
    })
}

fn get_counters() -> Option<Vec<NetIoSample>> {
    let net_dir = std::path::Path::new("/sys/class/net");
    let default_route = default_route_ifname().unwrap_or_default();
    // NetIO defaults to the default-route interface only.
    if default_route.is_empty() {
        return Some(Vec::new());
    }
    let sample = get_data(net_dir, &default_route, true)?;
    Some(vec![sample])
}

static BASELINE: Mutex<Option<(Vec<NetIoSample>, Instant)>> = Mutex::new(None);

/// ffPrepareNetIO: take the first counter snapshot early.
pub(crate) fn prepare() {
    let mut baseline = match BASELINE.lock() {
        Ok(baseline) => baseline,
        Err(poisoned) => poisoned.into_inner(),
    };
    if baseline.is_none()
        && let Some(counters) = get_counters()
    {
        *baseline = Some((counters, Instant::now()));
    }
}

/// The wrapper walks the 8-byte counter fields and turns deltas into
/// per-second rates over the elapsed window.
fn apply_rates(samples: &mut [NetIoSample], prev: &[NetIoSample], elapsed_ms: u64) -> bool {
    if samples.len() != prev.len() {
        return false;
    }
    for (curr, prev) in samples.iter_mut().zip(prev) {
        if curr.name != prev.name {
            return false;
        }
        let rate = |value: u64, prev: u64| {
            (value.saturating_sub(prev) as f64 * 1000.0 / elapsed_ms as f64) as u64
        };
        curr.rx_bytes = rate(curr.rx_bytes, prev.rx_bytes);
        curr.tx_bytes = rate(curr.tx_bytes, prev.tx_bytes);
        curr.rx_packets = rate(curr.rx_packets, prev.rx_packets);
        curr.tx_packets = rate(curr.tx_packets, prev.tx_packets);
        curr.rx_errors = rate(curr.rx_errors, prev.rx_errors);
        curr.tx_errors = rate(curr.tx_errors, prev.tx_errors);
        curr.rx_dropped = rate(curr.rx_dropped, prev.rx_dropped);
        curr.tx_dropped = rate(curr.tx_dropped, prev.tx_dropped);
    }
    true
}

/// ffDetectNetIO: the two-sample window with the per-second deltas.
fn detect() -> Result<Vec<NetIoSample>, &'static str> {
    let times1 = {
        let mut baseline = match BASELINE.lock() {
            Ok(baseline) => baseline,
            Err(poisoned) => poisoned.into_inner(),
        };
        match baseline.take() {
            Some((counters, start)) => {
                let elapsed = start.elapsed();
                if elapsed.as_millis() < WAIT_MS as u128 {
                    std::thread::sleep(Duration::from_millis(WAIT_MS) - elapsed);
                }
                Some((counters, start.elapsed().as_millis() as u64))
            },
            None => {
                let Some(counters) = get_counters() else {
                    return Err("opendir(\"/sys/class/net\") == nullptr");
                };
                std::thread::sleep(Duration::from_millis(WAIT_MS));
                Some((counters, WAIT_MS))
            },
        }
    };
    let Some((counters1, elapsed_ms)) = times1 else {
        return Err("No network interfaces found");
    };
    if counters1.is_empty() {
        return Err("No network interfaces found");
    }

    let mut counters2 = match get_counters() {
        Some(counters) => counters,
        None => return Err("opendir(\"/sys/class/net\") == nullptr"),
    };
    if !apply_rates(&mut counters2, &counters1, elapsed_ms) {
        return Err("Different number of network interfaces. Network change?");
    }

    Ok(counters2)
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let Ok(counters2) = detect() else {
        return Vec::new();
    };

    counters2
        .iter()
        .enumerate()
        .map(|(i, inf)| {
            let name = if inf.name.is_empty() {
                "unknown".to_string()
            } else {
                inf.name.clone()
            };
            let df = &instance.display_format;
            let value = if let Some(format) = crate::modules::entry_format(instance.entry) {
                let mut rx_size = String::new();
                crate::format::size_append_num(&mut rx_size, inf.rx_bytes, df);
                rx_size.push_str("/s");
                let mut tx_size = String::new();
                crate::format::size_append_num(&mut tx_size, inf.tx_bytes, df);
                tx_size.push_str("/s");
                let args = [
                    crate::format_args::FormatArg { name: "rx-size", value: crate::format_args::ArgValue::Str(&rx_size) },
                    crate::format_args::FormatArg { name: "tx-size", value: crate::format_args::ArgValue::Str(&tx_size) },
                    crate::format_args::FormatArg { name: "ifname", value: crate::format_args::ArgValue::Str(&name) },
                    crate::format_args::FormatArg { name: "is-default-route", value: crate::format_args::ArgValue::Bool(inf.default_route) },
                    crate::format_args::FormatArg { name: "rx-bytes", value: crate::format_args::ArgValue::UInt64(inf.rx_bytes) },
                    crate::format_args::FormatArg { name: "tx-bytes", value: crate::format_args::ArgValue::UInt64(inf.tx_bytes) },
                    crate::format_args::FormatArg { name: "rx-packets", value: crate::format_args::ArgValue::UInt64(inf.rx_packets) },
                    crate::format_args::FormatArg { name: "tx-packets", value: crate::format_args::ArgValue::UInt64(inf.tx_packets) },
                    crate::format_args::FormatArg { name: "rx-errors", value: crate::format_args::ArgValue::UInt64(inf.rx_errors) },
                    crate::format_args::FormatArg { name: "tx-errors", value: crate::format_args::ArgValue::UInt64(inf.tx_errors) },
                    crate::format_args::FormatArg { name: "rx-drops", value: crate::format_args::ArgValue::UInt64(inf.rx_dropped) },
                    crate::format_args::FormatArg { name: "tx-drops", value: crate::format_args::ArgValue::UInt64(inf.tx_dropped) },
                ];
                crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                )
            } else {
                let mut value = String::new();
                crate::format::size_append_num(&mut value, inf.rx_bytes, df);
                value.push_str("/s (IN) - ");
                crate::format::size_append_num(&mut value, inf.tx_bytes, df);
                value.push_str("/s (OUT)");
                value
            };
            Row::new(
                &format!("{} ({name})", instance.display_name("netio")),
                value,
            )
            .with_key_args(vec![
                crate::modules::RowKeyArg::uint("index", crate::modules::numbered_index(i, counters2.len())),
                crate::modules::RowKeyArg::text("ifname", inf.name.clone()),
            ])
        })
        .collect()
}



/// ffGenerateNetIOJsonResult: the per-second deltas over the default set of
/// interfaces (defaultRouteOnly is a module option not exposed here, so all
/// /sys/class/net entries appear).
pub fn json(_instance: &Instance) -> JsonOutcome {
    match detect() {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(samples) => {
            let mut arr = Json::Array(Vec::new());
            for inf in &samples {
                let mut obj = Json::obj();
                obj.push("name", inf.name.clone());
                obj.push("defaultRoute", inf.default_route);
                obj.push("txBytes", inf.tx_bytes);
                obj.push("rxBytes", inf.rx_bytes);
                obj.push("txPackets", inf.tx_packets);
                obj.push("rxPackets", inf.rx_packets);
                obj.push("rxErrors", inf.rx_errors);
                obj.push("txErrors", inf.tx_errors);
                obj.push("rxDrops", inf.rx_dropped);
                obj.push("txDrops", inf.tx_dropped);
                arr.push_value(obj);
            }
            JsonOutcome::Result(arr)
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rates_are_deltas_over_elapsed() {
        let prev = super::NetIoSample {
            name: "wlan0".to_string(),
            default_route: true,
            rx_bytes: 1000,
            tx_bytes: 500,
            rx_packets: 0,
            tx_packets: 0,
            rx_errors: 0,
            tx_errors: 0,
            rx_dropped: 0,
            tx_dropped: 0,
        };
        let mut curr = prev.clone();
        curr.rx_bytes = 3000;
        curr.tx_bytes = 2500;
        let mut samples = [curr.clone()];
        assert!(super::apply_rates(&mut samples, &[prev], 500));
        // 2000 bytes over 0.5s
        assert_eq!(samples[0].rx_bytes, 4000);
        assert_eq!(samples[0].tx_bytes, 4000);
    }
}
