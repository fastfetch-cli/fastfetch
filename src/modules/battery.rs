//! `battery` module: port of detection/battery/battery_linux.c and
//! modules/battery/battery.c. Batteries are enumerated from
//! /sys/class/power_supply: entries of type "Battery" (skipping absent
//! ones, "Mains" supplies — which set the shared AC-connected bit — and
//! "Device"-scoped batteries). The default value is
//! "<capacity>% [(<duration> remaining)] [<statuses>]"; a "Full" or
//! "Not charging" battery carries no status bits, so no brackets print
//! at all. The `temp` option (shared ffTempsParseJsonObject semantics)
//! enables the sysfs temperature read, in deci-degrees divided by 10.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

// FFBatteryStatus bits, in the printer's append order.
const STATUS_UNKNOWN: u8 = 1 << 0;
const STATUS_AC_CONNECTED: u8 = 1 << 1;
const STATUS_USB_CONNECTED: u8 = 1 << 2;
const STATUS_WIRELESS_CONNECTED: u8 = 1 << 3;
const STATUS_CHARGING: u8 = 1 << 4;
const STATUS_DISCHARGING: u8 = 1 << 5;
const STATUS_CRITICAL: u8 = 1 << 6;

pub struct BatteryResult {
    pub manufacturer: String,
    pub manufacture_date: String,
    pub model_name: String,
    pub technology: String,
    pub serial: String,
    pub status: u8,
    pub capacity: f64,
    pub cycle_count: u32,
    /// Seconds until empty, -1 if unknown (upstream int32_t timeRemaining).
    pub time_remaining: i32,
    /// FF_BATTERY_TEMP_UNSET (-DBL_MAX) unless `temp` asked for the read.
    pub temperature: f64,
}

/// FF_BATTERY_TEMP_UNSET: -DBL_MAX, never a real temperature.
const TEMP_UNSET: f64 = -f64::MAX;

/// The FFBatteryOptions our detection and rendering consume: the shared
/// `temp` flag plus its green/yellow thresholds.
pub(crate) struct BatteryOptions {
    temp: bool,
    temp_range: super::TempRange,
}

impl BatteryOptions {
    fn from_instance(instance: &Instance) -> Self {
        let mut options = Self { temp: false, temp_range: super::TempRange::default() };
        let Some(entry) = instance.entry else {
            return options;
        };
        if let Some(value) = entry.get("temp") {
            options.temp = super::parse_temp(value, &mut options.temp_range);
        }
        options
    }
}

/// ffStrbufToSInt: the leading integer or the default.
fn to_i64(text: &str, default: i64) -> i64 {
    text.trim().parse().unwrap_or(default)
}

/// calcTimeRemaining: `amountFile` is charge_now (uAh) or energy_now
/// (uWh), `rateFile` current_now (uA) or power_now (uW).
fn calc_time_remaining(path: &std::path::Path, amount_file: &str, rate_file: &str) -> i32 {
    let Some(amount_text) = util::read_trimmed_in(path, amount_file) else {
        return -1;
    };
    let amount = to_i64(&amount_text, 0);
    if amount <= 0 || amount > i64::MAX / 3600 {
        return -1;
    }
    let Some(rate_text) = util::read_trimmed_in(path, rate_file) else {
        return -1;
    };
    let rate = to_i64(&rate_text, 0);
    // Some drivers report a negative rate while discharging.
    let abs_rate = if rate < 0 { rate.wrapping_neg() as u64 } else { rate as u64 };
    if abs_rate == 0 {
        return -1;
    }
    let seconds = amount as u64 * 3600 / abs_rate;
    if seconds > i32::MAX as u64 { -1 } else { seconds as i32 }
}

fn get_time_remaining(path: &std::path::Path) -> i32 {
    if let Some(text) = util::read_trimmed_in(path, "time_to_empty_now") {
        return to_i64(&text, 0) as i32;
    }
    // A battery reports either charge (charge_*/current_now) or energy
    // (energy_*/power_now), e.g. the ACPI driver picks one based on units.
    let charge = calc_time_remaining(path, "charge_now", "current_now");
    if charge < 0 { calc_time_remaining(path, "energy_now", "power_now") } else { charge }
}

/// parseBattery: one power_supply directory; Mains/USB/Wireless supplies
/// return None after updating `connected_types`.
fn parse_battery(
    path: &std::path::Path,
    id: &str,
    connected_types: &mut u8,
    options: &BatteryOptions,
) -> Option<BatteryResult> {
    // present == '0' means the device exists but is not populated.
    if util::read_trimmed_in(path, "present").is_some_and(|text| text == "0") {
        return None;
    }

    // scope may not exist or must not be "Device".
    if util::read_trimmed_in(path, "scope").is_some_and(|scope| scope == "Device") {
        return None;
    }

    // type must exist.
    let battery_type = util::read_trimmed_in(path, "type")?;
    let supply_status = if battery_type == "Mains" {
        STATUS_AC_CONNECTED
    } else if battery_type.starts_with("USB") || battery_type == "BrickID" {
        STATUS_USB_CONNECTED
    } else if battery_type == "Wireless" {
        STATUS_WIRELESS_CONNECTED
    } else {
        0
    };
    if supply_status != 0 {
        let online = util::read_trimmed_in(path, "online").is_some_and(|text| text == "1");
        if online {
            *connected_types |= supply_status;
        }
        return None;
    }
    if battery_type != "Battery" {
        return None;
    }

    // capacity must exist.
    let capacity = util::read_trimmed_in(path, "capacity")?.parse().unwrap_or(0.0);

    let manufacturer = match util::read_trimmed_in(path, "manufacturer") {
        Some(text) => text,
        // asahi's SMC battery has no manufacturer file.
        None if id == "macsmc-battery" => "Apple Inc.".to_string(),
        None => String::new(),
    };
    let model_name = util::read_trimmed_in(path, "model_name").unwrap_or_default();
    let technology = util::read_trimmed_in(path, "technology").unwrap_or_default();

    let status_text = util::read_trimmed_in(path, "status").unwrap_or_default();
    let mut status = 0u8;
    let mut time_remaining = -1i32;

    // Unknown, Charging, Discharging, Not charging, Full — only the first
    // three map to status bits ("Full" and "Not charging" print none).
    if status_text == "Discharging" {
        status |= STATUS_DISCHARGING;
        time_remaining = get_time_remaining(path);
    } else if status_text == "Charging" {
        status |= STATUS_CHARGING;
    } else if status_text == "Unknown" {
        status |= STATUS_UNKNOWN;
    }

    if util::read_trimmed_in(path, "capacity_level").is_some_and(|level| level == "Critical") {
        status |= STATUS_CRITICAL;
    }

    let serial = util::read_trimmed_in(path, "serial_number").unwrap_or_default();

    let cycle_count = {
        let count = util::read_trimmed_in(path, "cycle_count")
            .map(|text| to_i64(&text, 0))
            .unwrap_or(0);
        if count < 0 || count > u32::MAX as i64 {
            0
        } else {
            count as u32
        }
    };

    let manufacture_date = (|| {
        let year = util::read_trimmed_in(path, "manufacture_year").map(|text| to_i64(&text, 0))?;
        if year <= 0 {
            return None;
        }
        let month = util::read_trimmed_in(path, "manufacture_month").map(|text| to_i64(&text, 0))?;
        if month <= 0 {
            return None;
        }
        let day = util::read_trimmed_in(path, "manufacture_day").map(|text| to_i64(&text, 0))?;
        if day <= 0 {
            return None;
        }
        Some(format!("{year:04}-{month:02}-{day:02}"))
    })()
    .unwrap_or_default();

    // options->temp gates the sysfs read: "temp" holds deci-degrees.
    let temperature = if options.temp {
        match util::read_trimmed_in(path, "temp") {
            Some(text) => match text.parse::<f64>() {
                Ok(value) => value / 10.0,
                Err(_) => TEMP_UNSET,
            },
            None => TEMP_UNSET,
        }
    } else {
        TEMP_UNSET
    };

    Some(BatteryResult {
        manufacturer,
        manufacture_date,
        model_name,
        technology,
        serial,
        status,
        capacity,
        cycle_count,
        time_remaining,
        temperature,
    })
}

fn detect(options: &BatteryOptions) -> Result<Vec<BatteryResult>, &'static str> {
    let mut results = Vec::new();
    let mut connected_types = 0u8;
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return Err("opendir(\"/sys/class/power_supply/\") == nullptr");
    };
    for entry in entries.filter_map(Result::ok) {
        let id = entry.file_name().to_string_lossy().into_owned();
        if id.starts_with('.') {
            continue;
        }
        if let Some(battery) = parse_battery(&entry.path(), &id, &mut connected_types, options) {
            results.push(battery);
        }
    }
    if connected_types != 0 {
        for battery in &mut results {
            battery.status |= connected_types;
        }
    }
    Ok(results)
}

/// The status text pieces, in ffPrintBattery's append order.
fn status_texts(status: u8) -> Vec<&'static str> {
    [
        (STATUS_AC_CONNECTED, "AC Connected"),
        (STATUS_USB_CONNECTED, "USB Connected"),
        (STATUS_WIRELESS_CONNECTED, "Wireless Connected"),
        (STATUS_CHARGING, "Charging"),
        (STATUS_DISCHARGING, "Discharging"),
        (STATUS_CRITICAL, "Critical"),
        (STATUS_UNKNOWN, "Unknown"),
    ]
    .into_iter()
    .filter(|(bit, _)| status & bit != 0)
    .map(|(_, text)| text)
    .collect()
}

/// printBattery's default format for one battery; the USB and wireless
/// bits are unreachable on Linux detection but kept for parity. The status
/// block hides under --percent-type hide-others; the duration's closing
/// " remaining)" prints even when the opening "(" was skipped (upstream
/// appends the pair around the number, paren only when the buffer is
/// non-empty).
fn item_value(
    battery: &BatteryResult,
    options: &BatteryOptions,
    percent: crate::format::PercentModuleConfig,
    ctx: &crate::format::PrintCtx,
    df: &crate::format::DisplayFormat,
) -> String {
    let percent_type_flags =
        if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };
    let mut value = String::new();
    let show_status =
        percent_type_flags & crate::format::percent_type::HIDE_OTHERS_BIT == 0 && battery.status != 0;
    if battery.capacity >= 0.0 {
        // The battery's { green: 50, yellow: 20 } thresholds: a high value
        // is good, so the color bands invert.
        if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
            crate::format::percent_append_bar(&mut value, battery.capacity, percent, ctx, df);
        }
        if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
            if !value.is_empty() {
                value.push(' ');
            }
            let parentheses = !value.is_empty();
            crate::format::percent_append_num(&mut value, battery.capacity, percent, parentheses, ctx, df);
        }
        if battery.time_remaining > 0 {
            if !value.is_empty() {
                value.push_str(" (");
            }
            crate::format::duration_append_num(&mut value, battery.time_remaining as u32 as u64, df);
            value.push_str(" remaining)");
        }
    }

    if show_status {
        let has_other_info = !value.is_empty();
        if has_other_info {
            value.push_str(" [");
        }
        value.push_str(&status_texts(battery.status).join(", "));
        if has_other_info {
            value.push(']');
        }
    }

    if battery.temperature != TEMP_UNSET {
        if !value.is_empty() {
            value.push_str(" - ");
        }
        crate::format::temps_append_num(
            &mut value,
            battery.temperature,
            crate::format::ColorRangeConfig {
                green: options.temp_range.green,
                yellow: options.temp_range.yellow,
            },
            ctx,
            df,
        );
    }

    value
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let options = BatteryOptions::from_instance(instance);
    let percent = super::percent_config(
        instance.entry,
        crate::format::PercentModuleConfig { green: 50, yellow: 20, type_flags: 0 },
    );
    let ctx = super::print_ctx(instance);
    let Ok(results) = detect(&options) else {
        // "opendir(...) == nullptr" is an error row, hidden by default.
        return Vec::new();
    };
    if results.is_empty() {
        // "No batteries found" is an error row, hidden by default.
        return Vec::new();
    }
    results
        .iter()
        .enumerate()
        .map(|(i, battery)| {
            let key = if battery.model_name.is_empty() {
                "Battery".to_string()
            } else {
                format!("{} ({})", instance.display_name("battery"), battery.model_name)
            };
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let df = &instance.display_format;
                let percent_type_flags = if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };
                let mut capacity_num = String::new();
                let mut capacity_bar = String::new();
                if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                    crate::format::percent_append_num(&mut capacity_num, battery.capacity, percent, false, &ctx, df);
                }
                if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                    crate::format::percent_append_bar(&mut capacity_bar, battery.capacity, percent, &ctx, df);
                }
                let mut temp_str = String::new();
                if battery.temperature != TEMP_UNSET {
                    crate::format::temps_append_num(
                        &mut temp_str,
                        battery.temperature,
                        crate::format::ColorRangeConfig {
                            green: options.temp_range.green,
                            yellow: options.temp_range.yellow,
                        },
                        &ctx,
                        df,
                    );
                }
                let time_remaining = if battery.time_remaining < 0 { 0 } else { battery.time_remaining as u32 };
                let seconds = time_remaining % 60;
                let minutes = (time_remaining / 60) % 60;
                let hours = (time_remaining / 3600) % 24;
                let days = time_remaining / 86400;
                let mut time_str = String::new();
                if battery.time_remaining > 0 {
                    crate::format::duration_append_num(&mut time_str, battery.time_remaining as u32 as u64, df);
                }
                let status: Vec<String> = status_texts(battery.status).into_iter().map(str::to_string).collect();
                let args = [
                    crate::format_args::FormatArg { name: "manufacturer", value: crate::format_args::ArgValue::Str(&battery.manufacturer) },
                    crate::format_args::FormatArg { name: "model-name", value: crate::format_args::ArgValue::Str(&battery.model_name) },
                    crate::format_args::FormatArg { name: "technology", value: crate::format_args::ArgValue::Str(&battery.technology) },
                    crate::format_args::FormatArg { name: "capacity", value: crate::format_args::ArgValue::Str(&capacity_num) },
                    crate::format_args::FormatArg { name: "status", value: crate::format_args::ArgValue::List(&status) },
                    crate::format_args::FormatArg { name: "temperature", value: crate::format_args::ArgValue::Str(&temp_str) },
                    crate::format_args::FormatArg { name: "cycle-count", value: crate::format_args::ArgValue::UInt(battery.cycle_count) },
                    crate::format_args::FormatArg { name: "serial", value: crate::format_args::ArgValue::Str(&battery.serial) },
                    crate::format_args::FormatArg { name: "manufacture-date", value: crate::format_args::ArgValue::Str(&battery.manufacture_date) },
                    crate::format_args::FormatArg { name: "capacity-bar", value: crate::format_args::ArgValue::Str(&capacity_bar) },
                    crate::format_args::FormatArg { name: "time-days", value: crate::format_args::ArgValue::UInt(days) },
                    crate::format_args::FormatArg { name: "time-hours", value: crate::format_args::ArgValue::UInt(hours) },
                    crate::format_args::FormatArg { name: "time-minutes", value: crate::format_args::ArgValue::UInt(minutes) },
                    crate::format_args::FormatArg { name: "time-seconds", value: crate::format_args::ArgValue::UInt(seconds) },
                    crate::format_args::FormatArg { name: "time-formatted", value: crate::format_args::ArgValue::Str(&time_str) },
                ];
                let value = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&key, value).with_key_args(vec![
                    crate::modules::RowKeyArg::uint("index", crate::modules::numbered_index(i, results.len())),
                    crate::modules::RowKeyArg::text("model-name", battery.model_name.clone()),
                ]);
            }
            Row::new(&key, item_value(battery, &options, percent, &ctx, &instance.display_format))
                .with_key_args(vec![
                    crate::modules::RowKeyArg::uint("index", crate::modules::numbered_index(i, results.len())),
                    crate::modules::RowKeyArg::text("model-name", battery.model_name.clone()),
                ])
        })
        .collect()
}

/// ffGenerateBatteryJsonResult: the status array uses the generator's
/// append order; the temperature is real only when detection filled it
/// and a non-positive time remaining prints null.
pub fn json(instance: &Instance) -> JsonOutcome {
    let options = BatteryOptions::from_instance(instance);
    match detect(&options) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(results) => {
            let mut arr = Json::Array(Vec::new());
            for battery in &results {
                let mut obj = Json::obj();
                obj.push("capacity", battery.capacity);
                obj.push("manufacturer", battery.manufacturer.clone());
                obj.push("manufactureDate", battery.manufacture_date.clone());
                obj.push("modelName", battery.model_name.clone());
                obj.push("technology", battery.technology.clone());
                obj.push("serial", battery.serial.clone());
                if battery.temperature != TEMP_UNSET {
                    obj.push("temperature", battery.temperature);
                } else {
                    obj.push("temperature", Json::Null);
                }
                obj.push("cycleCount", battery.cycle_count as u64);
                if battery.time_remaining > 0 {
                    obj.push("timeRemaining", battery.time_remaining as i64);
                } else {
                    obj.push("timeRemaining", Json::Null);
                }
                let mut status = Json::Array(Vec::new());
                for text in status_texts(battery.status) {
                    status.push_value(Json::Str(text.to_string()));
                }
                obj.push("status", status);
                arr.push_value(obj);
            }
            JsonOutcome::Result(arr)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(status: u8, capacity: f64, time_remaining: i32) -> BatteryResult {
        BatteryResult {
            manufacturer: String::new(),
            manufacture_date: String::new(),
            model_name: String::new(),
            technology: String::new(),
            serial: String::new(),
            status,
            capacity,
            cycle_count: 0,
            time_remaining,
            temperature: TEMP_UNSET,
        }
    }

    #[test]
    fn temp_option_value_shapes() {
        // ffTempsParseJsonObject: boolean, null, thresholds object, and the
        // two usage errors.
        let mut range = super::super::TempRange::default();
        let Ok(true_value) = crate::jsonc::Parser::parse("true", false) else { panic!("parse failed") };
        let Ok(null_value) = crate::jsonc::Parser::parse("null", false) else { panic!("parse failed") };
        let Ok(object_value) =
            crate::jsonc::Parser::parse(r#"{"green": 30, "yellow": 90}"#, false)
        else {
            panic!("parse failed")
        };
        assert!(super::super::parse_temp(&true_value, &mut range));
        assert!(!super::super::parse_temp(&null_value, &mut range));
        assert!(super::super::parse_temp(&object_value, &mut range));
        assert_eq!((range.green, range.yellow), (30, 90));
    }

    #[test]
    fn temperature_prints_after_the_statuses() {
        let options = super::BatteryOptions { temp: true, temp_range: super::super::TempRange::default() };
        let percent = crate::format::PercentModuleConfig { green: 50, yellow: 20, type_flags: 0 };
        let ctx = crate::format::PrintCtx { pipe: true, output_color: String::new() };
        let mut hot = battery(STATUS_DISCHARGING, 85.0, -1);
        hot.temperature = 95.5;
        assert_eq!(item_value(&hot, &options, percent, &ctx, &Default::default()), "85% [Discharging] - 95.5°C");
        // The capacity block prints even when no status bit is recognized.
        hot.status = 0;
        assert_eq!(item_value(&hot, &options, percent, &ctx, &Default::default()), "85% - 95.5°C");
        // A battery with no other info prints the bare temperature.
        hot.capacity = -1.0;
        assert_eq!(item_value(&hot, &options, percent, &ctx, &Default::default()), "95.5°C");
        // The unset sentinel prints nothing, even with temp enabled.
        let cold = battery(0, 50.0, -1);
        assert_eq!(item_value(&cold, &options, percent, &ctx, &Default::default()), "50%");
    }

    #[test]
    fn status_maps_sysfs_strings_to_bits() {
        assert_eq!(status_texts(STATUS_AC_CONNECTED), vec!["AC Connected"]);
        assert_eq!(
            status_texts(STATUS_AC_CONNECTED | STATUS_DISCHARGING | STATUS_CRITICAL),
            vec!["AC Connected", "Discharging", "Critical"]
        );
        // "Full" and "Not charging" map to no bit at all.
        assert_eq!(status_texts(0), Vec::<&str>::new());
    }

    #[test]
    fn value_matches_the_default_format() {
        let options = super::BatteryOptions { temp: false, temp_range: super::super::TempRange::default() };
        let percent = crate::format::PercentModuleConfig { green: 50, yellow: 20, type_flags: 0 };
        let ctx = crate::format::PrintCtx { pipe: true, output_color: String::new() };
        // A discharging battery with a known time remaining.
        assert_eq!(
            item_value(&battery(STATUS_DISCHARGING, 85.0, 95_400), &options, percent, &ctx, &Default::default()),
            "85% (1 day, 2 hours, 30 mins remaining) [Discharging]"
        );
        // A full battery has no status bits, so no brackets print.
        assert_eq!(item_value(&battery(0, 100.0, -1), &options, percent, &ctx, &Default::default()), "100%");
        // The status text alone still prints, without brackets (capacity 0
        // still passes the capacity >= 0 gate).
        assert_eq!(
            item_value(&battery(STATUS_AC_CONNECTED, 0.0, -1), &options, percent, &ctx, &Default::default()),
            "0% [AC Connected]"
        );
    }
}
