//! `cpu cache` module: cache hierarchy from /sys/devices/system/cpu/cpuN/
//! cache/indexM, ported from cpucache_linux.c. A cache instance is
//! identified by its shared_cpu_list (+level, size, line size, type); the
//! second cpu reporting the same instance is skipped, and the survivors are
//! grouped by size and type: "6x 48 KiB (D), ...".

use std::collections::HashSet;
use std::path::Path;

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CacheType {
    Data,
    Instruction,
    Unified,
    Trace,
}

struct CacheEntry {
    type_: CacheType,
    size: u64,
    num: u32,
    line_size: u32,
}

/// sysfs writes sizes like "48K"; strtoul stops at the suffix.
fn parse_leading_u64(text: &str) -> Option<u64> {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    text[..end].parse().ok()
}

/// ffCPUCacheAddItem: equal size+type caches accumulate into one entry.
fn add_item(caches: &mut Vec<CacheEntry>, type_: CacheType, size: u64, line_size: u32) {
    if let Some(entry) = caches.iter_mut().find(|entry| entry.type_ == type_ && entry.size == size)
    {
        entry.num += 1;
    } else {
        caches.push(CacheEntry {
            type_,
            size,
            num: 1,
            line_size,
        });
    }
}

fn parse_index(path: &Path) -> Option<(u32, u64, CacheType, u32, String)> {
    let level = parse_leading_u64(&util::read_trimmed_in(path, "level")?)? as u32;
    if !(1..=4).contains(&level) {
        return None;
    }
    let size_kb = parse_leading_u64(&util::read_trimmed_in(path, "size")?)?;
    if size_kb == 0 {
        return None;
    }
    let type_ = match util::read_trimmed_in(path, "type")?.chars().next()? {
        'I' => CacheType::Instruction,
        'D' => CacheType::Data,
        'U' => CacheType::Unified,
        'T' => CacheType::Trace,
        _ => return None,
    };
    let line_size = parse_leading_u64(&util::read_trimmed_in(path, "coherency_line_size").unwrap_or_default()).unwrap_or(0) as u32;
    let shared_list = util::read_trimmed_in(path, "shared_cpu_list").unwrap_or_default();
    Some((level, size_kb * 1024, type_, line_size, shared_list))
}

fn detect() -> Vec<Vec<CacheEntry>> {
    // One grouping per level L1..L4; the dedup set spans all of them.
    let mut result: [Vec<CacheEntry>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let mut seen = HashSet::new();
    let Ok(cpus) = std::fs::read_dir("/sys/devices/system/cpu") else {
        return Vec::new();
    };
    for cpu in cpus.flatten() {
        let cpu_name = cpu.file_name().to_string_lossy().into_owned();
        if !cpu_name.starts_with("cpu")
            || cpu_name[3..].chars().next().is_none_or(|c| !c.is_ascii_digit())
        {
            continue;
        }
        let Ok(indexes) = std::fs::read_dir(cpu.path().join("cache")) else {
            continue;
        };
        for index in indexes.flatten() {
            let index_name = index.file_name().to_string_lossy().into_owned();
            if !index_name.starts_with("index")
                || index_name[5..].chars().next().is_none_or(|c| !c.is_ascii_digit())
            {
                continue;
            }
            if let Some((level, size, type_, line_size, shared_list)) = parse_index(&index.path()) {
                // "[list]_level_size_type" — the shared list already pins
                // down one physical instance.
                let identity = format!("[{shared_list}]_{level}_{size}_{type_:?}");
                if seen.insert(identity) {
                    add_item(&mut result[(level - 1) as usize], type_, size, line_size);
                }
            }
        }
    }
    result.into()
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let levels = detect();

    levels
        .iter()
        .enumerate()
        .filter(|(_, caches)| !caches.is_empty())
        .map(|(level, caches)| {
            let mut value = String::new();
            let df = &instance.display_format;
            for cache in caches {
                if !value.is_empty() {
                    value.push_str(", ");
                }
                if cache.num > 1 {
                    value.push_str(&format!("{}x", cache.num));
                }
                crate::format::size_append_num(&mut value, cache.size, df);
                let letter = match cache.type_ {
                    CacheType::Data => 'D',
                    CacheType::Instruction => 'I',
                    CacheType::Unified => 'U',
                    CacheType::Trace => 'T',
                };
                value.push_str(&format!(" ({letter})"));
            }
            let key = format!("{} (L{})", instance.display_name("cpucache"), level + 1);
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let mut sum = 0u64;
                for cache in caches {
                    sum += cache.size * u64::from(cache.num);
                }
                let mut sum_pretty = String::new();
                crate::format::size_append_num(&mut sum_pretty, sum, df);
                let level_str = format!("L{}", level + 1);
                let args = [
                    crate::format_args::FormatArg { name: "result", value: crate::format_args::ArgValue::Str(&value) },
                    crate::format_args::FormatArg { name: "sum", value: crate::format_args::ArgValue::Str(&sum_pretty) },
                    crate::format_args::FormatArg { name: "level", value: crate::format_args::ArgValue::Str(&level_str) },
                ];
                let rendered = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&key, rendered).with_key_args(vec![
                    crate::modules::RowKeyArg::uint("index", level as u32 + 1),
                    crate::modules::RowKeyArg::text("level", level_str),
                ]);
            }
            Row::new(&key, value)
                .with_key_args(vec![
                    crate::modules::RowKeyArg::uint("index", level as u32 + 1),
                    crate::modules::RowKeyArg::text("level", format!("L{}", level + 1)),
                ])
        })
        .collect()
}



/// ffGenerateCPUCacheJsonResult: l1..l4 arrays, the prefix of non-empty
/// levels only; items carry size, num, lineSize and the type string.
pub fn json(_instance: &Instance) -> JsonOutcome {
    let levels = detect();
    let mut caches = Json::obj();
    for (index, level) in levels.iter().enumerate() {
        if level.is_empty() {
            break;
        }
        let mut arr = Json::Array(Vec::new());
        for entry in level {
            let mut obj = Json::obj();
            obj.push("size", entry.size);
            obj.push("num", entry.num as u64);
            obj.push("lineSize", entry.line_size as u64);
            obj.push(
                "type",
                match entry.type_ {
                    CacheType::Data => "data",
                    CacheType::Instruction => "instruction",
                    CacheType::Unified => "unified",
                    CacheType::Trace => "trace",
                },
            );
            arr.push_value(obj);
        }
        caches.push(&format!("l{}", index + 1), arr);
    }
    JsonOutcome::Result(caches)
}

#[cfg(test)]
mod tests {
    #[test]
    fn groups_caches_by_size_and_type() {
        let mut caches = Vec::new();
        // Six distinct cache instances of the same size and type collapse
        // into "6x".
        super::add_item(&mut caches, super::CacheType::Data, 48 * 1024, 64);
        super::add_item(&mut caches, super::CacheType::Data, 48 * 1024, 64);
        super::add_item(&mut caches, super::CacheType::Data, 48 * 1024, 64);
        super::add_item(&mut caches, super::CacheType::Data, 48 * 1024, 64);
        super::add_item(&mut caches, super::CacheType::Data, 48 * 1024, 64);
        super::add_item(&mut caches, super::CacheType::Data, 48 * 1024, 64);
        super::add_item(&mut caches, super::CacheType::Instruction, 32 * 1024, 64);
        assert_eq!(caches.len(), 2);
        assert_eq!(caches[0].num, 6);
        assert_eq!(caches[1].num, 1);
    }
}
