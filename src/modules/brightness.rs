//! `brightness` module: monitor brightness, ported from brightness_linux.c.
//! Kernel backlight devices under /sys/class/backlight, then external
//! displays over DDC/CI through the quarantined brightness_ddcci
//! submodule (I2C_RDWR, EDID, and fastfetch's i2c_cache.txt).

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

#[cfg(target_os = "linux")]
mod brightness_ddcci;

/// Monitor name from a 128-byte EDID block (descriptor tag 0xFC, else
/// PNP vendor + model hex).
pub(super) fn edid_name(edid: &[u8; 128]) -> String {
    let mut i = 0x36;
    while i < 0x7E {
        if edid[i] == 0 && edid[i + 3] == 0xFC {
            let raw = &edid[i + 5..i + 5 + 13];
            let end = raw.iter().position(|&b| b == 0x0A || b == 0).unwrap_or(raw.len());
            if end > 0 {
                return String::from_utf8_lossy(&raw[..end]).into_owned();
            }
        }
        i += 0x12;
    }

    // Vendor + model: three letters from the PNP id bits and the model hex.
    let vendor: [char; 3] = [
        ((((edid[8] >> 2) & 0x1F) as u16) + b'A' as u16 - 1) as u8 as char,
        ((((((edid[8] & 0x3) as u16) << 3) | (((edid[9] & 0xE0) as u16) >> 5)) + b'A' as u16 - 1)
            as u8) as char,
        ((((edid[9] & 0x1F) as u16) + b'A' as u16 - 1) as u8) as char,
    ];
    let model = edid[10] as u32 + ((edid[11] as u32) << 8);
    format!("{}{:04X}", vendor.iter().collect::<String>(), model)
}

struct Brightness {
    name: String,
    current: f64,
    max: f64,
    /// The backlight and DDC/CI backends both report a zero minimum.
    min: f64,
    builtin: bool,
}

fn detect_with_backlight(result: &mut Vec<Brightness>) {
    let Ok(entries) = std::fs::read_dir("/sys/class/backlight") else {
        return;
    };
    for entry in entries.flatten() {
        let entry_name = entry.file_name().to_string_lossy().into_owned();
        if entry_name.starts_with('.') {
            continue;
        }
        let Some(current) =
            util::read_trimmed_in(&entry.path(), "brightness").and_then(|v| v.parse::<f64>().ok())
        else {
            continue;
        };
        let Some(max) = util::read_trimmed_in(&entry.path(), "max_brightness")
            .and_then(|v| v.parse::<f64>().ok())
        else {
            continue;
        };

        // Monitor name: the EDID behind the device, else the DRM connector
        // name (cardN-XYZ → XYZ), else the sysfs entry name.
        let mut name = entry_name.clone();
        if let Ok(device) = std::fs::canonicalize(entry.path().join("device")) {
            let named = std::fs::read(device.join("edid"))
                .ok()
                .filter(|data| data.len() >= 128)
                .map(|data| {
                    let mut edid = [0u8; 128];
                    edid.copy_from_slice(&data[..128]);
                    edid_name(&edid)
                });
            name = match named {
                Some(name) => name,
                None => {
                    let connector =
                        device.to_string_lossy().rsplit('/').next().unwrap_or("").to_string();
                    if connector.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                        entry_name.clone()
                    } else if connector.starts_with("card")
                        && connector.chars().nth(4).is_some_and(|c| c.is_ascii_digit())
                    {
                        connector
                            .split_once('-')
                            .map_or(connector.clone(), |(_, rest)| rest.to_string())
                    } else {
                        connector
                    }
                },
            };
        }
        result.push(Brightness {
            name,
            current,
            max,
            min: 0.0,
            builtin: true,
        });
    }
}

struct BrightnessOptions {
    /// None means ddcciSleep: null (skip DDC/CI probing).
    ddcci_sleep: Option<u32>,
    compact: bool,
    errors: Vec<&'static str>,
}

impl BrightnessOptions {
    fn from_instance(instance: &Instance) -> Self {
        let mut options = Self { ddcci_sleep: Some(10), compact: false, errors: Vec::new() };
        let Some(entry) = instance.entry else {
            return options;
        };
        if let Some(value) = entry.get("ddcciSleep") {
            if matches!(value, crate::jsonc::Value::Null) {
                options.ddcci_sleep = None;
            } else if let Some(parsed) = crate::config::json_parse_uint32(value, u32::MAX - 1) {
                options.ddcci_sleep = Some(parsed);
            } else {
                options.errors.push("Property 'ddcciSleep' must be null or a non-negative integer less than 4294967295");
            }
        }
        if let Some(value) = entry.get("compact") {
            options.compact = value.as_bool() == Some(true);
        }
        options
    }
}

/// ffDetectBrightness: backlight entries first, then DDC/CI whenever the
/// display server reports more displays than backlight devices.
fn detect(timeout_ms: i32, ddcci_sleep: Option<u32>) -> Vec<Brightness> {
    let mut result = Vec::new();
    detect_with_backlight(&mut result);
    if let Some(sleep_ms) = ddcci_sleep {
        let display_count =
            crate::modules::display::detect(timeout_ms).map_or(0, |displays| displays.len());
        if result.len() < display_count {
            #[cfg(target_os = "linux")]
            for display in brightness_ddcci::detect(sleep_ms) {
                result.push(Brightness {
                    name: display.name,
                    current: display.current,
                    max: display.max,
                    min: display.min,
                    builtin: display.builtin,
                });
            }
            #[cfg(not(target_os = "linux"))]
            let _ = sleep_ms;
        }
    }
    result
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let options = BrightnessOptions::from_instance(instance);
    let percent = super::percent_config(instance.entry, crate::format::PercentModuleConfig { green: 100, yellow: 100, type_flags: 0 });
    let ctx = super::print_ctx(instance);
    let df = &instance.display_format;
    let percent_type_flags = if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };
    let result = detect(instance.processing_timeout, options.ddcci_sleep);

    let mut rows: Vec<Row> = if result.is_empty() {
        vec![Row::error(instance.display_name("brightness"), "No result is detected.")]
    } else if options.compact {
        let mut joined = String::new();
        for display in &result {
            if !joined.is_empty() {
                joined.push(' ');
            }
            let pct = (display.current - display.min) / (display.max - display.min) * 100.0;
            crate::format::percent_append_num(&mut joined, pct, percent, false, &ctx, df);
        }
        vec![Row::new(instance.display_name("brightness"), joined)]
    } else {
    result
        .iter()
        .enumerate()
        .map(|(i, display)| {
            // Brightness hardcodes green=100/yellow=100: the number is
            // green (red only past 100, impossible here).
            let pct = (display.current - display.min) / (display.max - display.min) * 100.0;
            let key = format!("{} ({})", instance.display_name("brightness"), display.name);
            let key_args = vec![
                crate::modules::RowKeyArg::uint("index", crate::modules::numbered_index(i, result.len())),
                crate::modules::RowKeyArg::text("name", display.name.clone()),
            ];
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let mut percentage = String::new();
                if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                    crate::format::percent_append_num(&mut percentage, pct, percent, false, &ctx, df);
                }
                let mut percentage_bar = String::new();
                if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                    crate::format::percent_append_bar(&mut percentage_bar, pct, percent, &ctx, df);
                }
                let args = [
                    crate::format_args::FormatArg { name: "percentage", value: crate::format_args::ArgValue::Str(&percentage) },
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&display.name) },
                    crate::format_args::FormatArg { name: "max", value: crate::format_args::ArgValue::Double(display.max) },
                    crate::format_args::FormatArg { name: "min", value: crate::format_args::ArgValue::Double(display.min) },
                    crate::format_args::FormatArg { name: "current", value: crate::format_args::ArgValue::Double(display.current) },
                    crate::format_args::FormatArg { name: "percentage-bar", value: crate::format_args::ArgValue::Str(&percentage_bar) },
                    crate::format_args::FormatArg { name: "is-builtin", value: crate::format_args::ArgValue::Bool(display.builtin) },
                ];
                let rendered = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&key, rendered).with_key_args(key_args);
            }
            let mut value = String::new();
            if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                crate::format::percent_append_bar(&mut value, pct, percent, &ctx, df);
            }
            if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                if !value.is_empty() {
                    value.push(' ');
                }
                let parentheses = !value.is_empty();
                crate::format::percent_append_num(&mut value, pct, percent, parentheses, &ctx, df);
            }
            value.push_str(if display.builtin { " [Built-in]" } else { " [External]" });
            Row::new(&key, value).with_key_args(key_args)
        })
        .collect()
    };
    if !options.errors.is_empty() {
        let mut with_errors: Vec<Row> = options
            .errors
            .iter()
            .map(|error| Row::error(instance.display_name("brightness"), *error))
            .collect();
        with_errors.append(&mut rows);
        rows = with_errors;
    }
    rows
}

/// ffGenerateBrightnessJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    let options = BrightnessOptions::from_instance(instance);
    let result = detect(instance.processing_timeout, options.ddcci_sleep);
    let mut arr = Json::Array(Vec::new());
    for display in &result {
        let mut obj = Json::obj();
        obj.push("name", display.name.clone());
        obj.push("max", display.max);
        obj.push("min", display.min);
        obj.push("current", display.current);
        obj.push("builtin", display.builtin);
        arr.push_value(obj);
    }
    JsonOutcome::Result(arr)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_edid_model_names() {
        let mut edid = [0u8; 128];
        edid[0x36] = 0;
        edid[0x39] = 0xFC;
        edid[0x3B] = b'X';
        edid[0x3C] = b'V';
        edid[0x3D] = b'2';
        edid[0x3E] = b'7';
        edid[0x3F] = b'1';
        edid[0x40] = b'U';
        edid[0x41] = 0x0A;
        assert_eq!(super::edid_name(&edid), "XV271U");

        let mut edid = [0u8; 128];
        edid[8] = 0x04;
        edid[9] = 0x43;
        assert_eq!(super::edid_name(&edid), "ABC0000");
    }
}
