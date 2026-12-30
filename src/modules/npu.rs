//! `npu` module: Neural Processing Units from /sys/class/accel, ported
//! from detection/npu/npu_linux.c and modules/npu/npu.c. The vendor
//! marketing name comes from vbnv, then DeviceTree compatible/of-name,
//! then the driver fallback; core count and max frequency are best-effort
//! from sysfs (the amdxdna DRM ioctl path is not ported).

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::{Row, numbered_index},
    util,
};

pub struct NpuDevice {
    pub name: String,
    /// Maximum frequency in MHz; 0 when unknown.
    pub frequency: u32,
    /// Core / AIE column count; 0 when unknown.
    pub core_count: u32,
}

fn leading_u32(text: &str) -> u32 {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    text[..end].parse().unwrap_or(0)
}

fn driver_fallback_name(driver: &str) -> String {
    match driver.to_ascii_lowercase().as_str() {
        "amdxdna" => "AMD XDNA NPU".to_string(),
        "intel_vpu" | "ivpu" => "Intel AI Boost NPU".to_string(),
        "qaic" => "Qualcomm Cloud AI".to_string(),
        "habanalabs" => "Habana Gaudi".to_string(),
        _ => driver.to_string(),
    }
}

fn first_positive(dev: &std::path::Path, candidates: &[&str]) -> u32 {
    for candidate in candidates {
        if let Some(value) = util::read_trimmed_in(dev, candidate) {
            let parsed = leading_u32(&value);
            if parsed > 0 {
                return parsed;
            }
        }
    }
    0
}

fn parse_uevent(content: &str) -> (String, String, String) {
    let mut driver = String::new();
    let mut of_name = String::new();
    let mut of_compatible = String::new();
    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "DRIVER" => driver = value.to_string(),
            "OF_NAME" => of_name = value.to_string(),
            "OF_COMPATIBLE_0" => of_compatible = value.to_string(),
            _ => {},
        }
    }
    (driver, of_name, of_compatible)
}

/// detectAppleAneName: compatible "apple,t<code>-ane" resolves through the
/// root DeviceTree compatible's Apple SoC code to "<SoC> Neural Engine".
fn detect_apple_ane_name(compatible: &str) -> Option<String> {
    let rest = compatible.strip_prefix("apple,t")?;
    if !rest.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if &rest[digits..] != "-ane" {
        return None;
    }
    if let Ok(content) = std::fs::read("/sys/firmware/devicetree/base/compatible") {
        for entry in content.split(|b| *b == 0).take(content.len()) {
            let Ok(entry) = std::str::from_utf8(entry) else {
                continue;
            };
            let Some(code_str) = entry.strip_prefix("apple,t") else {
                continue;
            };
            if !code_str.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                continue;
            }
            if let Ok(code) = code_str.parse::<u32>()
                && let Some(soc) = crate::modules::cpu::apple_code_to_name(code)
            {
                return Some(format!("{soc} Neural Engine"));
            }
            break;
        }
    }
    Some("Apple Neural Engine".to_string())
}

fn detect() -> Result<Vec<NpuDevice>, &'static str> {
    let Ok(entries) = std::fs::read_dir("/sys/class/accel") else {
        // No accel subsystem on this kernel: simply no NPU.
        return Ok(Vec::new());
    };
    let mut devices = Vec::new();
    for entry in entries.flatten() {
        let entry_name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = entry_name.strip_prefix("accel") else {
            continue;
        };
        if !rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            continue;
        }
        let dev = entry.path().join("device");
        let (driver, of_name, of_compatible) = util::read_file(&dev.join("uevent").to_string_lossy())
            .map(|content| parse_uevent(&content))
            .unwrap_or_default();

        let mut name = util::read_trimmed(&dev.join("vbnv").to_string_lossy())
            .map(|value| value.trim().to_string())
            .unwrap_or_default();
        if name.is_empty() {
            if let Some(apple_name) = detect_apple_ane_name(&of_compatible) {
                name = apple_name;
            } else if !of_compatible.is_empty() {
                name = of_compatible;
            } else if !of_name.is_empty() {
                name = of_name;
            } else {
                name = driver_fallback_name(&driver);
            }
        }

        let core_count = first_positive(
            &dev,
            &["num_cores", "num-cores", "cores", "core_count", "column_count", "aie_columns"],
        );
        let frequency = first_positive(&dev, &["npu_max_frequency_mhz", "freq/hw_max_freq"]);

        devices.push(NpuDevice { name, frequency, core_count });
    }
    Ok(devices)
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let Ok(devices) = detect() else {
        return Vec::new();
    };
    if devices.is_empty() {
        return vec![Row::error(instance.display_name("npu"), "No NPU detected")];
    }
    let df = &instance.display_format;
    devices
        .iter()
        .enumerate()
        .map(|(position, device)| {
            let index = numbered_index(position, devices.len());
            let mut frequency = String::new();
            crate::format::freq_append_num(&mut frequency, device.frequency, df);
            let name = device.name.trim().to_string();
            let key = if index == 0 {
                instance.display_name("npu").to_string()
            } else {
                format!("{} {index}", instance.display_name("npu"))
            };
            let mut row = if let Some(format) = crate::modules::entry_format(instance.entry) {
                let core_count = if device.core_count > 0 { device.core_count.to_string() } else { String::new() };
                let args = [
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&name) },
                    crate::format_args::FormatArg { name: "frequency", value: crate::format_args::ArgValue::Str(&frequency) },
                    crate::format_args::FormatArg { name: "core-count", value: crate::format_args::ArgValue::Str(&core_count) },
                ];
                let rendered = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                Row::new(&key, rendered)
            } else {
                let mut value = name;
                if device.core_count > 0 || !frequency.is_empty() {
                    value.push_str(" (");
                    let mut need_space = false;
                    if device.core_count > 0 {
                        value.push_str(&format!(
                            "{} core{}",
                            device.core_count,
                            if device.core_count > 1 { "s" } else { "" }
                        ));
                        need_space = true;
                    }
                    if !frequency.is_empty() {
                        if need_space {
                            value.push_str(", ");
                        }
                        value.push_str(&frequency);
                    }
                    value.push(')');
                }
                Row::new(&key, value)
            };
            row = row.with_index(index);
            row
        })
        .collect()
}

pub fn json(_instance: &Instance) -> JsonOutcome {
    let result = match detect() {
        Ok(result) => result,
        Err(error) => return JsonOutcome::Error(error.to_string()),
    };
    let mut arr = Json::Array(Vec::new());
    for device in &result {
        let mut obj = Json::obj();
        obj.push("name", device.name.trim().to_string());
        obj.push("frequency", u64::from(device.frequency));
        obj.push("coreCount", u64::from(device.core_count));
        arr.push_value(obj);
    }
    JsonOutcome::Result(arr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uevent_and_driver_fallbacks() {
        let (driver, of_name, compatible) = parse_uevent("DRIVER=amdxdna\nOF_NAME=npu\nOF_COMPATIBLE_0=vendor,npu\n");
        assert_eq!(driver, "amdxdna");
        assert_eq!(of_name, "npu");
        assert_eq!(compatible, "vendor,npu");
        assert_eq!(driver_fallback_name("amdxdna"), "AMD XDNA NPU");
        assert_eq!(driver_fallback_name("intel_vpu"), "Intel AI Boost NPU");
        assert_eq!(driver_fallback_name("ivpu"), "Intel AI Boost NPU");
        assert_eq!(driver_fallback_name("foo"), "foo");
        assert_eq!(leading_u32("1200 MHz"), 1200);
        assert_eq!(leading_u32("none"), 0);
    }
}
