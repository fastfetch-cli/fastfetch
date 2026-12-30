//! `mouse` module: pointing devices, ported from mouse_linux.c. The
//! /sys/class/input/mouseN entries name themselves through device/name; the
//! serial from uniq only feeds the JSON format upstream.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

pub struct MouseDevice {
    pub name: String,
    pub serial: String,
}

fn detect() -> Vec<MouseDevice> {
    let Ok(entries) = std::fs::read_dir("/sys/class/input") else {
        return Vec::new();
    };
    let mut devices = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("mouse")
            || name[5..].chars().next().is_none_or(|c| !c.is_ascii_digit())
        {
            continue;
        }
        if let Some(device_name) = util::read_trimmed_in(&entry.path(), "device/name") {
            devices.push(MouseDevice {
                serial: util::read_trimmed_in(&entry.path(), "device/uniq").unwrap_or_default(),
                name: device_name,
            });
        }
    }
    devices
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let devices = detect();
    if devices.is_empty() {
        // "No devices detected" is an error row, hidden by default.
        return Vec::new();
    }

    devices
        .iter()
        .enumerate()
        .map(|(index, device)| {
            let index = if devices.len() > 1 { index + 1 } else { 0 };
            let key = if index == 0 {
                "Mouse".to_string()
            } else {
                format!("{} {index}", instance.display_name("mouse"))
            };
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let args = [
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&device.name) },
                    crate::format_args::FormatArg { name: "serial", value: crate::format_args::ArgValue::Str(&device.serial) },
                ];
                let value = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&key, value).with_index(index as u32);
            }
            Row::new(&key, device.name.clone()).with_index(index as u32)
        })
        .collect()
}

/// ffGenerateMouseJsonResult: ignored is false (the ignores option is not
/// exposed).
pub fn json(_instance: &Instance) -> JsonOutcome {
    let devices = detect();
    let mut arr = Json::Array(Vec::new());
    for device in &devices {
        let mut obj = Json::obj();
        obj.push("serial", device.serial.clone());
        obj.push("name", device.name.clone());
        obj.push("ignored", false);
        arr.push_value(obj);
    }
    JsonOutcome::Result(arr)
}
