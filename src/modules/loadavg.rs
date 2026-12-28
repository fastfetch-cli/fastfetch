//! `loadavg` module: system load averages from /proc/loadavg.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

pub fn run(instance: &Instance) -> Vec<Row> {
    let Some(content) = util::read_file("/proc/loadavg") else {
        return Vec::new();
    };

    let averages: Vec<&str> = util::first_line(&content).split_whitespace().take(3).collect();
    if averages.len() < 3 {
        return Vec::new();
    }
    let values: Vec<f64> = averages.iter().filter_map(|token| token.parse().ok()).collect();
    let values: [f64; 3] = match values.as_slice() {
        [a, b, c] => [*a, *b, *c],
        _ => return Vec::new(),
    };

    if let Some(format) = crate::modules::entry_format(instance.entry) {
        let args = [
            crate::format_args::FormatArg { name: "loadavg1", value: crate::format_args::ArgValue::Double(values[0]) },
            crate::format_args::FormatArg { name: "loadavg2", value: crate::format_args::ArgValue::Double(values[1]) },
            crate::format_args::FormatArg { name: "loadavg3", value: crate::format_args::ArgValue::Double(values[2]) },
        ];
        let rendered = crate::format_args::parse_format_string(
            format, &args, args.len() as u32, &crate::format_args::EngineEnv::new(instance));
        return vec![Row::new(instance.display_name("loadavg"), rendered)];
    }
    vec![Row::new(instance.display_name("loadavg"), averages.join(", "))]
}

/// ffDetectLoadavg: /proc/loadavg's first three fields, else sysinfo().
fn detect() -> Result<[f64; 3], &'static str> {
    if let Some(content) = util::read_file("/proc/loadavg") {
        let values: Vec<f64> = util::first_line(&content)
            .split_whitespace()
            .take(3)
            .filter_map(|token| token.parse().ok())
            .collect();
        if values.len() == 3 {
            return Ok([values[0], values[1], values[2]]);
        }
    }

    // No sysinfo() fallback without libc: /proc/loadavg is authoritative
    // on Linux/Android, and its absence means no load data to report.
    Err("both /proc/loadavg and sysinfo() failed")
}

/// ffGenerateLoadavgJsonResult.
pub fn json(_instance: &Instance) -> JsonOutcome {
    match detect() {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(result) => {
            let mut arr = Json::Array(Vec::new());
            for value in result {
                arr.push_value(Json::F64(value));
            }
            JsonOutcome::Result(arr)
        },
    }
}
