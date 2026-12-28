#![allow(unsafe_code)]
//! Quarantined libc localtime_r/strftime bridge for `datetime`'s custom
//! format arguments, matching upstream's strftime field formatting and
//! the process locale.

use std::ffi::CStr;

pub(super) struct DateTimeFields {
    pub year: u16,
    pub year_short: u8,
    pub month: u8,
    pub month_pretty: String,
    pub month_name: String,
    pub month_name_short: String,
    pub week: u8,
    pub weekday: String,
    pub weekday_short: String,
    pub day_in_year: u16,
    pub day_in_month: u8,
    pub day_in_week: u8,
    pub day_pretty: String,
    pub hour: u8,
    pub hour_pretty: String,
    pub hour12: u8,
    pub hour12_pretty: String,
    pub minute: u8,
    pub minute_pretty: String,
    pub second: u8,
    pub second_pretty: String,
    pub offset_from_utc: String,
    pub timezone_name: String,
    pub am_pm: String,
}

fn strftime_field(format: &[u8], tm: &libc::tm) -> String {
    let mut buffer = [0 as libc::c_char; 64];
    // SAFETY: `format` is a NUL-terminated C string literal, `tm` is a live
    // libc::tm from localtime_r, and `buffer` has room for the fixed fields.
    let written = unsafe {
        libc::strftime(
            buffer.as_mut_ptr(),
            buffer.len(),
            format.as_ptr().cast(),
            tm as *const libc::tm,
        )
    };
    if written == 0 {
        return String::new();
    }
    // SAFETY: strftime NUL-terminates successfully written output.
    unsafe { CStr::from_ptr(buffer.as_ptr().cast()) }.to_string_lossy().into_owned()
}

pub(super) fn local_fields(epoch: i64) -> Option<DateTimeFields> {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `tm` is a valid writable libc::tm and localtime_r fills it.
    let result = unsafe { libc::localtime_r(&epoch, &mut tm) };
    if result.is_null() {
        return None;
    }
    let year = (tm.tm_year + 1900) as u16;
    let hour = tm.tm_hour as u8;
    let hour12 = if hour % 12 == 0 { 12 } else { hour % 12 };
    Some(DateTimeFields {
        year,
        year_short: (year % 100) as u8,
        month: (tm.tm_mon + 1) as u8,
        month_pretty: strftime_field(b"%m\0", &tm),
        month_name: strftime_field(b"%B\0", &tm),
        month_name_short: strftime_field(b"%b\0", &tm),
        week: strftime_field(b"%V\0", &tm).parse().unwrap_or(0),
        weekday: strftime_field(b"%A\0", &tm),
        weekday_short: strftime_field(b"%a\0", &tm),
        day_in_year: (tm.tm_yday + 1) as u16,
        day_in_month: tm.tm_mday as u8,
        day_in_week: if tm.tm_wday == 0 { 7 } else { tm.tm_wday as u8 },
        day_pretty: strftime_field(b"%d\0", &tm),
        hour,
        hour_pretty: strftime_field(b"%H\0", &tm),
        hour12,
        hour12_pretty: strftime_field(b"%I\0", &tm),
        minute: tm.tm_min as u8,
        minute_pretty: strftime_field(b"%M\0", &tm),
        second: tm.tm_sec as u8,
        second_pretty: strftime_field(b"%S\0", &tm),
        offset_from_utc: strftime_field(b"%z\0", &tm),
        timezone_name: strftime_field(b"%Z\0", &tm),
        am_pm: strftime_field(b"%p\0", &tm),
    })
}
