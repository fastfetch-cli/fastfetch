//! `monitor` module: the same display data as `display`, but with
//! fastfetch's monitor formatting, ported from monitor.c: "2560x1440 px @
//! 179.877 Hz - 600x340 mm (27.15 inches, 108.18 ppi) [HDR Compatible]".

use crate::{
    instance::Instance,
    json::JsonOutcome,
    modules::{Row, display},
};

/// %g of the refresh rate rounded to three decimals (monitor.c).
fn format_refresh(refresh: f64) -> String {
    let rounded = ((refresh * 1000.0 + 0.5) as i64) as f64 / 1000.0;
    let mut text = format!("{rounded:.3}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

fn format_value(
    width: u32,
    height: u32,
    refresh: f64,
    physical_mm: (u32, u32),
    hdr: bool,
) -> String {
    let mut value = format!("{width}x{height} px");
    if refresh > 0.0 {
        value.push_str(&format!(" @ {} Hz", format_refresh(refresh)));
    }
    let inch = f64::hypot(f64::from(physical_mm.0), f64::from(physical_mm.1)) / 25.4;
    if inch > 0.0 {
        let ppi = f64::hypot(f64::from(width), f64::from(height)) / inch;
        value.push_str(&format!(
            " - {}x{} mm ({inch:.2} inches, {ppi:.2} ppi)",
            physical_mm.0, physical_mm.1
        ));
    }
    if hdr {
        value.push_str(" [HDR Compatible]");
    }
    value
}

fn row(instance: &Instance, name: &str, value: String, index: u32) -> Row {
    let key_args = vec![
        crate::modules::RowKeyArg::uint("index", index),
        crate::modules::RowKeyArg::text("name", name),
    ];
    if name.is_empty() {
        Row::new(instance.display_name("monitor"), value).with_key_args(key_args)
    } else {
        Row::new(&format!("{} ({name})", instance.display_name("monitor")), value).with_key_args(key_args)
    }
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let Some(displays) = display::detect(instance.processing_timeout) else {
        return Vec::new();
    };
    if let Some(format) = crate::modules::entry_format(instance.entry) {
        return displays
            .iter()
            .enumerate()
            .map(|(i, display)| {
                let inch = f64::hypot(f64::from(display.physical_width), f64::from(display.physical_height)) / 25.4;
                let ppi = if inch > 0.0 {
                    f64::hypot(f64::from(display.width), f64::from(display.height)) / inch
                } else {
                    0.0
                };
                let hdr_compatible = display.hdr_status == display::HDR_SUPPORTED
                    || display.hdr_status == display::HDR_ENABLED;
                let args = [
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&display.name) },
                    crate::format_args::FormatArg { name: "width", value: crate::format_args::ArgValue::UInt(display.width) },
                    crate::format_args::FormatArg { name: "height", value: crate::format_args::ArgValue::UInt(display.height) },
                    crate::format_args::FormatArg { name: "physical-width", value: crate::format_args::ArgValue::UInt(display.physical_width) },
                    crate::format_args::FormatArg { name: "physical-height", value: crate::format_args::ArgValue::UInt(display.physical_height) },
                    crate::format_args::FormatArg { name: "inch", value: crate::format_args::ArgValue::Double(inch) },
                    crate::format_args::FormatArg { name: "ppi", value: crate::format_args::ArgValue::Double(ppi) },
                    crate::format_args::FormatArg { name: "manufacture-year", value: crate::format_args::ArgValue::UInt(u32::from(display.manufacture_year)) },
                    crate::format_args::FormatArg { name: "manufacture-week", value: crate::format_args::ArgValue::UInt(u32::from(display.manufacture_week)) },
                    crate::format_args::FormatArg { name: "serial", value: crate::format_args::ArgValue::Str(&display.serial) },
                    crate::format_args::FormatArg { name: "refresh-rate", value: crate::format_args::ArgValue::Double(display.refresh) },
                    crate::format_args::FormatArg { name: "hdr-compatible", value: crate::format_args::ArgValue::Bool(hdr_compatible) },
                ];
                let value = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                row(instance, &display.name, value, crate::modules::numbered_index(i, displays.len()))
            })
            .collect();
    }
    displays
        .iter()
        .enumerate()
        .map(|(i, display)| {
            let hdr_compatible = display.hdr_status == display::HDR_SUPPORTED
                || display.hdr_status == display::HDR_ENABLED;
            let value = format_value(
                display.width,
                display.height,
                display.refresh,
                (display.physical_width, display.physical_height),
                hdr_compatible,
            );
            row(instance, &display.name, value, crate::modules::numbered_index(i, displays.len()))
        })
        .collect()
}

/// ffGenerateMonitorJsonResult: the module is a Display alias.
pub fn json(_instance: &Instance) -> JsonOutcome {
    JsonOutcome::Error("Monitor module is an alias of Display module".to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn formats_like_monitor_c() {
        assert_eq!(super::format_refresh(179.877), "179.877");
        assert_eq!(super::format_refresh(60.0), "60");
        assert_eq!(super::format_refresh(59.94), "59.94");
        assert_eq!(
            super::format_value(2560, 1440, 179.877, (600, 340), true),
            "2560x1440 px @ 179.877 Hz - 600x340 mm (27.15 inches, 108.18 ppi) [HDR Compatible]"
        );
        assert_eq!(super::format_value(1920, 1080, 0.0, (0, 0), false), "1920x1080 px");
    }

    #[test]
    fn finds_hdr_metadata_blocks() {
        let mut edid = vec![0u8; 256];
        // CTA-861 extension: tag 0x02, version 3, DTD offset, and one
        // extended block (tag 0x07) with the HDR Static Metadata DB (6).
        edid[128] = 0x02;
        edid[129] = 0x03;
        edid[130] = 0x04 + 4; // data blocks end after our block
        edid[132] = (0x07 << 5) | 2; // extended block, length 2
        edid[133] = 6; // HDR SMDB
        assert!(super::display::hdr_compatible(&edid));

        // No extension block: too short.
        assert!(!super::display::hdr_compatible(&edid[..128]));
        // Extended tag 5 (video capability) instead of 6/7.
        edid[133] = 5;
        assert!(!super::display::hdr_compatible(&edid));
    }
}
