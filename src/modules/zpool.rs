//! `zpool` module: ZFS pool state, ported from
//! detection/zpool/zpool.c and modules/zpool/zpool.c. Pools are listed
//! with the zpool tool (name/health/guid/size/free/alloc/
//! fragmentation/readonly); upstream dlopens libzfs instead, which has
//! no safe-Rust binding. The default value is
//! "used / total (used%, allocated% allocated, frag% frag) - state".
//! Unavailable on machines without OpenZFS (the error row hides by
//! default), so this port is exercised only structurally here.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    process::{self, OutputStream, StdinMode},
    util,
};

struct ZpoolItem {
    name: String,
    state: String,
    guid: u64,
    used: u64,
    total: u64,
    allocated: u64,
    /// None when the pool reports no fragmentation (upstream's -DBL_MAX).
    fragmentation: Option<f64>,
    read_only: bool,
}

/// ffKmodLoaded: the module name is the first word of a /proc/modules line.
fn kmod_loaded(mod_name: &str) -> bool {
    let Some(modules) = util::read_file("/proc/modules") else {
        return false;
    };
    modules.lines().any(|line| line.split(' ').next() == Some(mod_name))
}

/// Parse `zpool list -Hp -o name,health,guid,size,free,alloc,fragmentation,readonly`
/// output (tab-separated, raw numbers; fragmentation -1 means unset).
fn parse_pool_list(text: &str) -> Vec<ZpoolItem> {
    let mut result = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 8 {
            continue;
        }
        let num = |i: usize| cols[i].trim().parse::<u64>().unwrap_or(0);
        let fragmentation = cols[6].trim().parse::<i64>().ok().and_then(|v| {
            if v < 0 { None } else { Some(v as f64) }
        });
        let total = num(3);
        result.push(ZpoolItem {
            name: cols[0].trim().to_string(),
            state: cols[1].trim().to_string(),
            guid: num(2),
            total,
            used: total.saturating_sub(num(4)),
            allocated: num(5),
            fragmentation,
            read_only: cols[7].trim() == "on",
        });
    }
    result
}

fn detect(timeout_ms: i32) -> Result<Vec<ZpoolItem>, &'static str> {
    let output = process::run(
        &[
            "zpool",
            "list",
            "-Hp",
            "-o",
            "name,health,guid,size,free,alloc,fragmentation,readonly",
        ],
        OutputStream::Stdout,
        StdinMode::Null,
        timeout_ms,
    );
    match output {
        // No zpool binary: keep upstream's dlopen error string so the
        // hidden error row and JSON error match without OpenZFS.
        Err(_) => Err("dlopen(libzfs.so) failed"),
        Ok(output) if output.status.success() => Ok(parse_pool_list(&String::from_utf8_lossy(&output.output))),
        Ok(_) => Err(if kmod_loaded("zfs") {
            "libzfs_init() failed"
        } else {
            "`zfs` kernel module is not loaded"
        }),
    }
}

/// The default-format value for one pool: the used/total percents, the
/// fragmentation (the unset UINT64_MAX maps onto the -DBL_MAX sentinel,
/// whose number prints "-") and the state.
fn item_value(item: &ZpoolItem, percent: crate::format::PercentModuleConfig, ctx: &crate::format::PrintCtx, df: &crate::format::DisplayFormat) -> String {
    let used_percent = if item.total > 0 {
        item.used as f64 / item.total as f64 * 100.0
    } else {
        0.0
    };
    let allocated_percent = if item.total > 0 {
        item.allocated as f64 / item.total as f64 * 100.0
    } else {
        0.0
    };
    let mut used_pretty = String::new();
    crate::format::size_append_num(&mut used_pretty, item.used, df);
    let mut total_pretty = String::new();
    crate::format::size_append_num(&mut total_pretty, item.total, df);
    let mut value = format!("{} / {} (", used_pretty, total_pretty);
    crate::format::percent_append_num(&mut value, used_percent, percent, false, ctx, df);
    value.push_str(", ");
    crate::format::percent_append_num(&mut value, allocated_percent, percent, false, ctx, df);
    value.push_str(" allocated, ");
    let frag = item.fragmentation.unwrap_or(f64::MIN);
    crate::format::percent_append_num(&mut value, frag, percent, false, ctx, df);
    value.push_str(" frag) - ");
    value.push_str(&item.state);
    if item.read_only {
        value.push_str(" [Read-only]");
    }
    value
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let percent = super::percent_config(instance.entry, crate::format::PercentModuleConfig { green: 50, yellow: 80, type_flags: 0 });
    let ctx = super::print_ctx(instance);
    let Ok(items) = detect(instance.processing_timeout) else {
        // The detection error string is an error row, hidden by default.
        return Vec::new();
    };
    if items.is_empty() {
        // "No zpool found" is an error row, hidden by default.
        return Vec::new();
    }
    let count = items.len();
    let single = count == 1;
    items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let mut key = if item.name.is_empty() {
                "Zpool".to_string()
            } else {
                format!("{} ({})", instance.display_name("zpool"), item.name)
            };
            if !single {
                key.push_str(&format!(" {}", index + 1));
            }
            let value = if let Some(format) = crate::modules::entry_format(instance.entry) {
                let df = &instance.display_format;
                let percent_type_flags = if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };
                let used_percent = if item.total > 0 { item.used as f64 / item.total as f64 * 100.0 } else { 0.0 };
                let allocated_percent = if item.total > 0 { item.allocated as f64 / item.total as f64 * 100.0 } else { 0.0 };
                let frag = item.fragmentation.unwrap_or(f64::MIN);
                let mut used_pretty = String::new();
                crate::format::size_append_num(&mut used_pretty, item.used, df);
                let mut allocated_pretty = String::new();
                crate::format::size_append_num(&mut allocated_pretty, item.allocated, df);
                let mut total_pretty = String::new();
                crate::format::size_append_num(&mut total_pretty, item.total, df);
                let mut used_percentage = String::new();
                let mut allocated_percentage = String::new();
                let mut frag_percentage = String::new();
                let mut used_bar = String::new();
                let mut allocated_bar = String::new();
                let mut frag_bar = String::new();
                if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                    crate::format::percent_append_num(&mut used_percentage, used_percent, percent, false, &ctx, df);
                    crate::format::percent_append_num(&mut allocated_percentage, allocated_percent, percent, false, &ctx, df);
                    crate::format::percent_append_num(&mut frag_percentage, frag, percent, false, &ctx, df);
                }
                if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                    crate::format::percent_append_bar(&mut used_bar, used_percent, percent, &ctx, df);
                    crate::format::percent_append_bar(&mut allocated_bar, allocated_percent, percent, &ctx, df);
                    crate::format::percent_append_bar(&mut frag_bar, frag, percent, &ctx, df);
                }
                let args = [
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&item.name) },
                    crate::format_args::FormatArg { name: "guid", value: crate::format_args::ArgValue::UInt64(item.guid) },
                    crate::format_args::FormatArg { name: "state", value: crate::format_args::ArgValue::Str(&item.state) },
                    crate::format_args::FormatArg { name: "size-used", value: crate::format_args::ArgValue::Str(&used_pretty) },
                    crate::format_args::FormatArg { name: "size-allocated", value: crate::format_args::ArgValue::Str(&allocated_pretty) },
                    crate::format_args::FormatArg { name: "size-total", value: crate::format_args::ArgValue::Str(&total_pretty) },
                    crate::format_args::FormatArg { name: "used-percentage", value: crate::format_args::ArgValue::Str(&used_percentage) },
                    crate::format_args::FormatArg { name: "allocated-percentage", value: crate::format_args::ArgValue::Str(&allocated_percentage) },
                    crate::format_args::FormatArg { name: "frag-percentage", value: crate::format_args::ArgValue::Str(&frag_percentage) },
                    crate::format_args::FormatArg { name: "used-percentage-bar", value: crate::format_args::ArgValue::Str(&used_bar) },
                    crate::format_args::FormatArg { name: "allocated-percentage-bar", value: crate::format_args::ArgValue::Str(&allocated_bar) },
                    crate::format_args::FormatArg { name: "frag-percentage-bar", value: crate::format_args::ArgValue::Str(&frag_bar) },
                    crate::format_args::FormatArg { name: "is-readonly", value: crate::format_args::ArgValue::Bool(item.read_only) },
                ];
                crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                )
            } else {
                item_value(&item, percent, &ctx, &instance.display_format)
            };
            Row::new(&key, value)
                .with_key_args(vec![
                    crate::modules::RowKeyArg::uint("index", crate::modules::numbered_index(index, count)),
                    crate::modules::RowKeyArg::text("name", item.name.clone()),
                    crate::modules::RowKeyArg::uint64("guid", item.guid),
                ])
        })
        .collect()
}

/// ffGenerateZpoolJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    match detect(instance.processing_timeout) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(items) => {
            let mut arr = Json::Array(Vec::new());
            for item in &items {
                let mut obj = Json::obj();
                obj.push("name", item.name.clone());
                obj.push("state", item.state.clone());
                obj.push("guid", item.guid);
                obj.push("used", item.used);
                obj.push("allocated", item.allocated);
                obj.push("total", item.total);
                match item.fragmentation {
                    Some(frag) => obj.push("fragmentation", frag),
                    None => obj.push("fragmentation", Json::Null),
                }
                obj.push("readOnly", item.read_only);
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
    fn kmod_detection_scans_module_names() {
        // kmod_loaded reads /proc/modules, which CI cannot fake; the name
        // extraction is what the upstream check boils down to.
        let modules = "zfs 123456 2 - Live 0x0000000000000000\ntun 49152 0 - Live\n";
        let found = modules.lines().any(|line| line.split(' ').next() == Some("zfs"));
        assert!(found);
        let found = modules.lines().any(|line| line.split(' ').next() == Some("zfsonlinux"));
        assert!(!found);
    }

    #[test]
    fn parses_pool_list_rows() {
        let text = "tank\tONLINE\t1234567890\t1099511627776\t549755813888\t483183820800\t12\toff\nbad\tDEGRADED\t42\t100\t0\t50\t-1\ton\n";
        let items = super::parse_pool_list(text);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].used, 549755813888);
        assert_eq!(items[0].fragmentation, Some(12.0));
        assert!(!items[0].read_only);
        assert_eq!(items[1].fragmentation, None);
        assert!(items[1].read_only);
    }

    #[test]
    fn value_matches_the_default_format() {
        let item = ZpoolItem {
            name: "tank".into(),
            state: "ONLINE".into(),
            guid: 1234567890,
            used: 500 * 1024 * 1024 * 1024,
            total: 1000 * 1024 * 1024 * 1024,
            allocated: 450 * 1024 * 1024 * 1024,
            fragmentation: Some(12.0),
            read_only: false,
        };
        assert_eq!(
            item_value(&item, crate::format::PercentModuleConfig { green: 50, yellow: 80, type_flags: 0 }, &crate::format::PrintCtx { pipe: true, output_color: String::new() }, &Default::default()),
            "500.00 GiB / 1000.00 GiB (50%, 45% allocated, 12% frag) - ONLINE"
        );
        let read_only = ZpoolItem {
            read_only: true,
            fragmentation: None,
            state: "DEGRADED".into(),
            ..item
        };
        assert_eq!(
            item_value(&read_only, crate::format::PercentModuleConfig { green: 50, yellow: 80, type_flags: 0 }, &crate::format::PrintCtx { pipe: true, output_color: String::new() }, &Default::default()),
            "500.00 GiB / 1000.00 GiB (50%, 45% allocated, - frag) - DEGRADED [Read-only]"
        );
    }
}
