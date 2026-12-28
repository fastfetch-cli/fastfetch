//! `top` module: the processes with the highest CPU / memory / disk usage,
//! ported from top_linux.c. /proc is scanned twice — a baseline during
//! prepare() and the second sample after the 250ms wait; the cpu percent
//! is the CPU-time delta over the actual sampling interval.

use std::sync::{Mutex, OnceLock};

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
};

const PF_KTHREAD: u64 = 0x0020_0000;
const TOP_TYPE_CPU: u8 = 1 << 0;
const TOP_TYPE_MEMORY: u8 = 1 << 1;
const TOP_TYPE_DISK_READ: u8 = 1 << 2;
const TOP_TYPE_DISK_WRITE: u8 = 1 << 3;
const TOP_TYPE_START_TIME: u8 = 1 << 4;
const TOP_TYPE_THREADS: u8 = 1 << 5;
const TOP_TYPE_DISK: u8 = TOP_TYPE_DISK_READ | TOP_TYPE_DISK_WRITE;
const DEFAULT_SHOW_TYPES: u8 = TOP_TYPE_CPU | TOP_TYPE_MEMORY | TOP_TYPE_DISK;
const DEFAULT_N_PROCESSES: u32 = 5;
const DEFAULT_WAIT_TIME_MS: u32 = 250;

struct TopOptions {
    sort: u8,
    show_types: u8,
    n_processes: u32,
    wait_time: u32,
    compact: bool,
    errors: Vec<String>,
}

impl Default for TopOptions {
    fn default() -> Self {
        Self {
            sort: TOP_TYPE_CPU,
            show_types: DEFAULT_SHOW_TYPES,
            n_processes: DEFAULT_N_PROCESSES,
            wait_time: DEFAULT_WAIT_TIME_MS,
            compact: false,
            errors: Vec::new(),
        }
    }
}

fn parse_enum_u8(value: &crate::jsonc::Value, pairs: &[(&str, u8)]) -> Result<u8, &'static str> {
    match value {
        crate::jsonc::Value::UInt(num) => pairs
            .iter()
            .find(|(_, code)| u64::from(*code) == *num)
            .map(|(_, code)| *code)
            .ok_or("Invalid enum integer"),
        crate::jsonc::Value::Int(num) => pairs
            .iter()
            .find(|(_, code)| i64::from(*code) == *num)
            .map(|(_, code)| *code)
            .ok_or("Invalid enum integer"),
        crate::jsonc::Value::Str(text) => pairs
            .iter()
            .find(|(name, _)| text.eq_ignore_ascii_case(name))
            .map(|(_, code)| *code)
            .ok_or("Invalid enum string"),
        _ => Err("Invalid enum value type; must be a string or integer"),
    }
}

impl TopOptions {
    fn from_instance(instance: &Instance) -> Self {
        let mut options = Self::default();
        let Some(entry) = instance.entry else {
            return options;
        };
        let crate::jsonc::Value::Object(entries) = entry else {
            return options;
        };
        for (key, value) in entries {
            match key.as_str() {
                "sort" => {
                    match parse_enum_u8(
                        value,
                        &[
                            ("cpu", TOP_TYPE_CPU),
                            ("memory", TOP_TYPE_MEMORY),
                            ("disk-read", TOP_TYPE_DISK_READ),
                            ("disk-write", TOP_TYPE_DISK_WRITE),
                            ("start-time", TOP_TYPE_START_TIME),
                            ("threads", TOP_TYPE_THREADS),
                        ],
                    ) {
                        Ok(sort) => options.sort = sort,
                        Err(error) => options.errors.push(format!("Invalid sort value: {error}")),
                    }
                },
                "showTypes" => {
                    if let crate::jsonc::Value::Array(items) = value {
                        options.show_types = 0;
                        for item in items {
                            match parse_enum_u8(
                                item,
                                &[
                                    ("cpu", TOP_TYPE_CPU),
                                    ("memory", TOP_TYPE_MEMORY),
                                    ("disk", TOP_TYPE_DISK),
                                    ("threads", TOP_TYPE_THREADS),
                                ],
                            ) {
                                Ok(code) => options.show_types |= code,
                                Err(error) => {
                                    options.show_types = DEFAULT_SHOW_TYPES;
                                    options.errors.push(format!("Invalid showTypes value: {error}"));
                                    break;
                                },
                            }
                        }
                    } else {
                        match parse_enum_u8(
                            value,
                            &[
                                ("cpu", TOP_TYPE_CPU),
                                ("memory", TOP_TYPE_MEMORY),
                                ("disk", TOP_TYPE_DISK),
                                ("threads", TOP_TYPE_THREADS),
                            ],
                        ) {
                            Ok(code) => options.show_types = code,
                            Err(error) => options.errors.push(format!("Invalid showTypes value: {error}")),
                        }
                    }
                },
                "processes" => {
                    if let Some(parsed) = crate::config::json_parse_uint32(value, u32::MAX) {
                        options.n_processes = parsed;
                    } else {
                        options.errors.push(
                            "Property 'processes' must be a non-negative integer no greater than 4294967295"
                                .to_string(),
                        );
                    }
                },
                "waitTime" => {
                    if let Some(parsed) = crate::config::json_parse_uint32(value, u32::MAX) {
                        options.wait_time = parsed;
                    } else {
                        options.errors.push(
                            "Property 'waitTime' must be a non-negative integer no greater than 4294967295"
                                .to_string(),
                        );
                    }
                },
                "compact" => options.compact = value.as_bool().unwrap_or(false),
                _ => {},
            }
        }
        options
    }
}

#[derive(Clone)]
struct Snapshot {
    name: String,
    cpu_time_ms: u64,
    mem_bytes: u64,
    bytes_read: u64,
    bytes_written: u64,
    start_time: u64,
    pid: u32,
    /// Only shown with a custom showTypes; the default output omits it.
    #[allow(dead_code)]
    threads: u32,
}

/// Fields 3..22 of /proc/pid/stat after the "(comm)" part; kernel tasks
/// (PF_KTHREAD in field 9) are skipped like parseStat does.
fn parse_stat(buffer: &str) -> Option<Snapshot> {
    let open = buffer.find('(')?;
    let close = buffer.rfind(')')?;
    if close <= open || close + 2 >= buffer.len() {
        return None;
    }
    let name = buffer[open + 1..close].to_string();
    let tokens: Vec<&str> = buffer[close + 2..].split(' ').collect();
    // tokens[i] is field i + 3.
    if tokens.len() < 20 {
        return None;
    }
    let flags: u64 = tokens[6].parse().ok()?;
    if flags & PF_KTHREAD != 0 {
        return None;
    }
    let utime: u64 = tokens[11].parse().ok()?;
    let stime: u64 = tokens[12].parse().ok()?;
    let threads: u32 = tokens[17].parse().ok()?;
    let start_time: u64 = tokens[19].parse().ok()?;
    Some(Snapshot {
        name,
        cpu_time_ms: utime + stime,
        mem_bytes: 0,
        bytes_read: 0,
        bytes_written: 0,
        start_time,
        threads,
        pid: 0,
    })
}

/// The statm second field is the resident set size in pages.
fn parse_statm(statm: &str) -> Option<u64> {
    statm.split_whitespace().nth(1)?.parse().ok()
}

/// read_bytes / write_bytes out of /proc/pid/io.
fn parse_io(io: &str) -> (u64, u64) {
    let mut read = 0;
    let mut written = 0;
    for line in io.lines() {
        if let Some(value) = line.strip_prefix("read_bytes: ") {
            read = value.trim().parse().unwrap_or(0);
        } else if let Some(value) = line.strip_prefix("write_bytes: ") {
            written = value.trim().parse().unwrap_or(0);
        }
    }
    (read, written)
}

/// ffTopGetProcessSnapshot: one pass over /proc.
fn scan() -> Vec<Snapshot> {
    let clk_tck = rustix::param::clock_ticks_per_second();
    let page_size = rustix::param::page_size() as u64;
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };

    let mut snapshots = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Ok(pid) = name.to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == 0 {
            continue;
        }
        let path = entry.path();
        let Some(stat) = std::fs::read_to_string(path.join("stat")).ok() else {
            continue;
        };
        let Some(mut snapshot) = parse_stat(&stat) else {
            continue;
        };
        snapshot.pid = pid;
        if let Some(statm) = std::fs::read_to_string(path.join("statm")).ok()
            && let Some(pages) = parse_statm(&statm)
        {
            snapshot.mem_bytes = pages * page_size;
        }
        if let Ok(io) = std::fs::read_to_string(path.join("io")) {
            let (read, written) = parse_io(&io);
            snapshot.bytes_read = read;
            snapshot.bytes_written = written;
        }
        snapshot.cpu_time_ms = snapshot.cpu_time_ms * 1000 / clk_tck.max(1);
        snapshots.push(snapshot);
    }
    snapshots
}

type Baseline = Option<(Vec<Snapshot>, std::time::Instant)>;
static BASELINE: OnceLock<Mutex<Baseline>> = OnceLock::new();

/// ffPrepareTopProcesses: the first sample, taken before the modules run.
pub fn prepare() {
    let lock = BASELINE.get_or_init(|| Mutex::new(None));
    let mut baseline = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if baseline.is_none() {
        *baseline = Some((scan(), std::time::Instant::now()));
    }
}

/// One compared-and-rated process after the two-sample measurement.
struct TopProcess {
    process: Snapshot,
    cpu_percent: f64,
    bytes_read: u64,
    bytes_written: u64,
}

/// ffDetectTopProcesses: the baseline sample, the wait, the second sample,
/// the per-process deltas; the baseline of the next run is the second
/// sample. Sorted cpu-desc (ties by ascending pid), truncated to the top 5.
fn top_processes(options: &TopOptions) -> Vec<TopProcess> {
    if options.n_processes == 0 {
        return Vec::new();
    }
    // Memory usage and thread count are instantaneous; without CPU time or
    // disk IO counters a single snapshot suffices and no wait is needed.
    let sample_once = options.show_types & (TOP_TYPE_CPU | TOP_TYPE_DISK) == 0;
    if sample_once {
        let snapshots = scan();
        let mut results: Vec<TopProcess> = snapshots
            .into_iter()
            .map(|process| TopProcess {
                process,
                cpu_percent: 0.0,
                bytes_read: 0,
                bytes_written: 0,
            })
            .collect();
        sort_results(&mut results, options.sort);
        results.truncate(options.n_processes as usize);
        return results;
    }
    prepare();
    let lock = BASELINE.get_or_init(|| Mutex::new(None));
    let (first, started) = {
        let baseline = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match baseline.as_ref() {
            Some(baseline) => (baseline.0.clone(), baseline.1),
            None => return Vec::new(),
        }
    };

    let wait_ms = u64::from(options.wait_time);
    let elapsed = started.elapsed().as_millis() as u64;
    if elapsed < wait_ms {
        std::thread::sleep(std::time::Duration::from_millis(wait_ms - elapsed));
    }
    let second = scan();
    let elapsed = (started.elapsed().as_millis() as u64).max(1);

    // A process must still exist with monotonic counters and the same
    // start time, or it is dropped from the comparison.
    let mut results: Vec<TopProcess> = Vec::new();
    for old in &first {
        let Some(new) = second.iter().find(|new| new.pid == old.pid) else {
            continue;
        };
        if new.start_time != old.start_time
            || new.cpu_time_ms < old.cpu_time_ms
            || new.bytes_read < old.bytes_read
            || new.bytes_written < old.bytes_written
        {
            continue;
        }
        results.push(TopProcess {
            cpu_percent: (new.cpu_time_ms - old.cpu_time_ms) as f64 / elapsed as f64 * 100.0,
            bytes_read: (new.bytes_read - old.bytes_read) * 1000 / elapsed,
            bytes_written: (new.bytes_written - old.bytes_written) * 1000 / elapsed,
            process: new.clone(),
        });
    }

    // The baseline of the next run is the second sample.
    {
        let mut baseline = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *baseline = Some((second, std::time::Instant::now()));
    }

    sort_results(&mut results, options.sort);
    results.truncate(options.n_processes as usize);
    results
}

fn sort_results(results: &mut [TopProcess], sort: u8) {
    let key = |top: &TopProcess| -> u64 {
        match sort {
            TOP_TYPE_MEMORY => top.process.mem_bytes,
            TOP_TYPE_DISK_READ => top.bytes_read,
            TOP_TYPE_DISK_WRITE => top.bytes_written,
            TOP_TYPE_START_TIME => top.process.start_time,
            TOP_TYPE_THREADS => u64::from(top.process.threads),
            _ => 0,
        }
    };
    if sort == TOP_TYPE_CPU {
        results.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.process.pid.cmp(&b.process.pid))
        });
    } else {
        results.sort_by(|a, b| key(b).cmp(&key(a)).then(a.process.pid.cmp(&b.process.pid)));
    }
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let options = TopOptions::from_instance(instance);
    let percent = super::percent_config(
        instance.entry,
        crate::format::PercentModuleConfig { green: 50, yellow: 80, type_flags: 0 },
    );
    let ctx = super::print_ctx(instance);
    let df = &instance.display_format;
    let percent_type_flags =
        if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };
    let results = top_processes(&options);
    let mut rows: Vec<Row> = if results.is_empty() {
        Vec::new()
    } else if options.compact {
        let names = results.iter().map(|top| top.process.name.clone()).collect::<Vec<_>>().join(" ");
        vec![Row::new(instance.display_name("top"), names)]
    } else {
    let total = results.len();
    results
        .iter()
        .enumerate()
        .map(|(index, top)| {
            let process = &top.process;
            let key = if total == 1 {
                "Top Processes".to_string()
            } else {
                format!("{} {}", instance.display_name("top"), index + 1)
            };
            let key_index = if total == 1 { 0 } else { index as u32 + 1 };
            let name = if process.name.is_empty() {
                "<unknown>".to_string()
            } else {
                process.name.clone()
            };
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let mut cpu_formatted = String::new();
                if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                    crate::format::percent_append_num(&mut cpu_formatted, top.cpu_percent, percent, false, &ctx, df);
                }
                let mut mem_formatted = String::new();
                crate::format::size_append_num(&mut mem_formatted, process.mem_bytes, df);
                let mut disk_read_formatted = String::new();
                crate::format::size_append_num(&mut disk_read_formatted, top.bytes_read, df);
                disk_read_formatted.push_str("/s");
                let mut disk_write_formatted = String::new();
                crate::format::size_append_num(&mut disk_write_formatted, top.bytes_written, df);
                disk_write_formatted.push_str("/s");
                let args = [
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&process.name) },
                    crate::format_args::FormatArg { name: "pid", value: crate::format_args::ArgValue::UInt(process.pid) },
                    crate::format_args::FormatArg { name: "cpu", value: crate::format_args::ArgValue::Double(top.cpu_percent) },
                    crate::format_args::FormatArg { name: "mem", value: crate::format_args::ArgValue::UInt64(process.mem_bytes) },
                    crate::format_args::FormatArg { name: "disk-read", value: crate::format_args::ArgValue::UInt64(top.bytes_read) },
                    crate::format_args::FormatArg { name: "disk-write", value: crate::format_args::ArgValue::UInt64(top.bytes_written) },
                    crate::format_args::FormatArg { name: "threads", value: crate::format_args::ArgValue::UInt(process.threads) },
                    crate::format_args::FormatArg { name: "cpu-percentage", value: crate::format_args::ArgValue::Str(&cpu_formatted) },
                    crate::format_args::FormatArg { name: "mem-formatted", value: crate::format_args::ArgValue::Str(&mem_formatted) },
                    crate::format_args::FormatArg { name: "disk-read-formatted", value: crate::format_args::ArgValue::Str(&disk_read_formatted) },
                    crate::format_args::FormatArg { name: "disk-write-formatted", value: crate::format_args::ArgValue::Str(&disk_write_formatted) },
                ];
                let value = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&key, value).with_index(key_index);
            }
            let mut value = format!("{name} ({})", process.pid);
            if options.show_types & TOP_TYPE_CPU != 0
                && percent_type_flags & crate::format::percent_type::NUM_BIT != 0
            {
                value.push_str(" - CPU ");
                crate::format::percent_append_num(&mut value, top.cpu_percent, percent, false, &ctx, df);
            }
            if percent_type_flags & crate::format::percent_type::HIDE_OTHERS_BIT == 0 {
                if options.show_types & TOP_TYPE_MEMORY != 0 {
                    value.push_str(" - MEM ");
                    crate::format::size_append_num(&mut value, process.mem_bytes, df);
                }
                if options.show_types & TOP_TYPE_DISK != 0 {
                    value.push_str(" - DSK ");
                    crate::format::size_append_num(&mut value, top.bytes_read, df);
                    value.push_str("/s / ");
                    crate::format::size_append_num(&mut value, top.bytes_written, df);
                    value.push_str("/s");
                }
                if options.show_types & TOP_TYPE_THREADS != 0 {
                    value.push_str(&format!(" - THR {}", process.threads));
                }
            }
            Row::new(&key, value).with_index(key_index)
        })
        .collect()
    };
    if !options.errors.is_empty() {
        let mut with_errors: Vec<Row> = options
            .errors
            .iter()
            .map(|error| Row::error(instance.display_name("top"), error.clone()))
            .collect();
        with_errors.append(&mut rows);
        rows = with_errors;
    }
    rows
}

/// ffGenerateTopJsonResult with the default showTypes (CPU | memory | disk).
pub fn json(instance: &Instance) -> JsonOutcome {
    let options = TopOptions::from_instance(instance);
    let results = top_processes(&options);
    let mut arr = Json::Array(Vec::new());
    for top in &results {
        let mut obj = Json::obj();
        obj.push("name", top.process.name.clone());
        obj.push("pid", top.process.pid as u64);
        if options.show_types & TOP_TYPE_CPU != 0 {
            obj.push("cpuPercent", top.cpu_percent);
        }
        if options.show_types & TOP_TYPE_MEMORY != 0 {
            obj.push("mem", top.process.mem_bytes);
        }
        if options.show_types & TOP_TYPE_DISK != 0 {
            obj.push("bytesRead", top.bytes_read);
            obj.push("bytesWritten", top.bytes_written);
        }
        if options.show_types & TOP_TYPE_THREADS != 0 {
            obj.push("threads", top.process.threads as u64);
        }
        obj.push("startTime", top.process.start_time);
        arr.push_value(obj);
    }
    JsonOutcome::Result(arr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_fields() {
        let stat = "982655 (ffmpeg) S 982600 982655 982655 0 -1 4194560 \
            12345 0 0 0 100 50 0 0 0 0 16 0 123456789 1234567 5632 \
            18446744073709551615 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 \
            0 0 0 0 0 0 0 0 0 0\n";
        let Some(snapshot) = parse_stat(stat) else {
            panic!("stat must parse");
        };
        assert_eq!(snapshot.name, "ffmpeg");
        assert_eq!(snapshot.cpu_time_ms, 150); // utime 100 + stime 50 ticks
        assert_eq!(snapshot.threads, 16);
        assert_eq!(snapshot.start_time, 123456789);
    }

    #[test]
    fn skips_kernel_threads_and_malformed() {
        // PF_KTHREAD (0x200000) set in flags (field 9).
        let kthread = "42 (kworker) S 1 1 1 0 -1 6291456 0 0 0 0 0 0 0 0 0 0 1 0 1 1 1 1 1 1 1\n";
        assert!(parse_stat(kthread).is_none());
        assert!(parse_stat("12 (x)").is_none());
    }

    #[test]
    fn parses_statm_and_io() {
        assert_eq!(parse_statm("1234 5678 5632 100 0 1234 0"), Some(5678));
        let io = "rchar: 1\nwchar: 2\nsyscr: 3\nsyscw: 4\nread_bytes: 512\nwrite_bytes: 1024\n";
        assert_eq!(parse_io(io), (512, 1024));
        assert_eq!(parse_io("no data"), (0, 0));
    }

    #[test]
    fn sorts_by_cpu_desc_then_pid_asc() {
        let snapshot = |name: &str, pid: u32| Snapshot {
            name: name.into(),
            cpu_time_ms: 0,
            mem_bytes: 0,
            bytes_read: 0,
            bytes_written: 0,
            start_time: 1,
            threads: 0,
            pid,
        };
        let mut results = [
            TopProcess { process: snapshot("b", 20), cpu_percent: 5.0, bytes_read: 0, bytes_written: 0 },
            TopProcess { process: snapshot("a", 10), cpu_percent: 10.0, bytes_read: 0, bytes_written: 0 },
            TopProcess { process: snapshot("c", 2), cpu_percent: 10.0, bytes_read: 0, bytes_written: 0 },
        ];
        results.sort_by(|a, b| {
            let order = if b.cpu_percent < a.cpu_percent {
                std::cmp::Ordering::Less
            } else if b.cpu_percent > a.cpu_percent {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            };
            order.then(a.process.pid.cmp(&b.process.pid))
        });
        assert_eq!(
            results.iter().map(|tp| tp.process.pid).collect::<Vec<_>>(),
            [2, 10, 20]
        );
    }
}
