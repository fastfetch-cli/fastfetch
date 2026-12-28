//! `datetime` module: the local time, ported from datetime.c
//! default format %F %T (yyyy-MM-dd HH:mm:ss) in the local timezone.

use crate::{
    instance::Instance,
    json::JsonOutcome,
    modules::Row,
    util,
};

#[cfg(unix)]
mod datetime_ffi;

/// Current epoch milliseconds (clock_gettime CLOCK_REALTIME equivalent).
fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let ms = now_millis();
    if let Some(format) = crate::modules::entry_format(instance.entry) {
        #[cfg(unix)]
        if let Some(fields) = datetime_ffi::local_fields((ms / 1000) as i64) {
            let year = u32::from(fields.year);
            let year_short = u32::from(fields.year_short);
            let month = u32::from(fields.month);
            let week = u32::from(fields.week);
            let day_in_year = u32::from(fields.day_in_year);
            let day_in_month = u32::from(fields.day_in_month);
            let day_in_week = u32::from(fields.day_in_week);
            let hour = u32::from(fields.hour);
            let hour12 = u32::from(fields.hour12);
            let minute = u32::from(fields.minute);
            let second = u32::from(fields.second);
            let args = [
                crate::format_args::FormatArg { name: "year", value: crate::format_args::ArgValue::UInt(year) },
                crate::format_args::FormatArg { name: "year-short", value: crate::format_args::ArgValue::UInt(year_short) },
                crate::format_args::FormatArg { name: "month", value: crate::format_args::ArgValue::UInt(month) },
                crate::format_args::FormatArg { name: "month-pretty", value: crate::format_args::ArgValue::Str(&fields.month_pretty) },
                crate::format_args::FormatArg { name: "month-name", value: crate::format_args::ArgValue::Str(&fields.month_name) },
                crate::format_args::FormatArg { name: "month-name-short", value: crate::format_args::ArgValue::Str(&fields.month_name_short) },
                crate::format_args::FormatArg { name: "week", value: crate::format_args::ArgValue::UInt(week) },
                crate::format_args::FormatArg { name: "weekday", value: crate::format_args::ArgValue::Str(&fields.weekday) },
                crate::format_args::FormatArg { name: "weekday-short", value: crate::format_args::ArgValue::Str(&fields.weekday_short) },
                crate::format_args::FormatArg { name: "day-in-year", value: crate::format_args::ArgValue::UInt(day_in_year) },
                crate::format_args::FormatArg { name: "day-in-month", value: crate::format_args::ArgValue::UInt(day_in_month) },
                crate::format_args::FormatArg { name: "day-in-week", value: crate::format_args::ArgValue::UInt(day_in_week) },
                crate::format_args::FormatArg { name: "hour", value: crate::format_args::ArgValue::UInt(hour) },
                crate::format_args::FormatArg { name: "hour-pretty", value: crate::format_args::ArgValue::Str(&fields.hour_pretty) },
                crate::format_args::FormatArg { name: "hour-12", value: crate::format_args::ArgValue::UInt(hour12) },
                crate::format_args::FormatArg { name: "hour-12-pretty", value: crate::format_args::ArgValue::Str(&fields.hour12_pretty) },
                crate::format_args::FormatArg { name: "minute", value: crate::format_args::ArgValue::UInt(minute) },
                crate::format_args::FormatArg { name: "minute-pretty", value: crate::format_args::ArgValue::Str(&fields.minute_pretty) },
                crate::format_args::FormatArg { name: "second", value: crate::format_args::ArgValue::UInt(second) },
                crate::format_args::FormatArg { name: "second-pretty", value: crate::format_args::ArgValue::Str(&fields.second_pretty) },
                crate::format_args::FormatArg { name: "offset-from-utc", value: crate::format_args::ArgValue::Str(&fields.offset_from_utc) },
                crate::format_args::FormatArg { name: "timezone-name", value: crate::format_args::ArgValue::Str(&fields.timezone_name) },
                crate::format_args::FormatArg { name: "day-pretty", value: crate::format_args::ArgValue::Str(&fields.day_pretty) },
                crate::format_args::FormatArg { name: "am-pm", value: crate::format_args::ArgValue::Str(&fields.am_pm) },
            ];
            let rendered = crate::format_args::parse_format_string(
                format,
                &args,
                args.len() as u32,
                &crate::format_args::EngineEnv::new(instance),
            );
            return vec![Row::new(instance.display_name("datetime"), rendered)];
        }
    }
    let text = util::time_to_short_str(ms);
    if text.is_empty() {
        return Vec::new();
    }
    vec![Row::new(instance.display_name("datetime"), text)]
}

/// ffGenerateDateTimeJsonResult: ffTimeToFullStr(ffTimeGetNow()).
pub fn json(_instance: &Instance) -> JsonOutcome {
    JsonOutcome::Result(util::time_to_full_str(now_millis()).into())
}
