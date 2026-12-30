//! `bluetooth` module: BlueZ devices over the system bus, ported from
//! bluetooth_linux.c. org.freedesktop.DBus.ObjectManager.GetManagedObjects
//! is walked for object paths containing /dev_; the Device1 interface yields
//! name, address, icon, connected state and the stack bits (Class = seen
//! over BR/EDR, Appearance = LE-only), Battery1 the percentage, and RSSI is
//! mapped onto the 0..100 signal-quality scale. Unpaired devices and
//! disconnected ones (unless configured) are skipped; by default only
//! connected devices print.

use std::sync::OnceLock;

use crate::{
    dbus,
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

/// ffRssiToSignalQuality: -50 dBm and above is a perfect link, -100 and
/// below none, linear in between.
fn rssi_to_signal_quality(rssi: i64) -> f64 {
    if rssi >= -50 {
        100.0
    } else if rssi <= -100 {
        0.0
    } else {
        (rssi + 100) as f64 * 2.0
    }
}

#[derive(Default)]
struct Device {
    name: String,
    address: String,
    /// The Device1 Icon property, upstream's `type` field.
    r#type: String,
    connected: bool,
    battery: u8,
    classic: bool,
    le: bool,
    /// RSSI mapped onto 0..100; unset when the property is absent.
    signal_quality: Option<f64>,
}

/// connectedDevices: /sys/class/bluetooth entries whose name contains a ':'
/// are connected devices (hci0:1 style names).
fn connected_devices() -> u32 {
    let Ok(entries) = std::fs::read_dir("/sys/class/bluetooth") else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().contains(':'))
        .count() as u32
}

/// One property of Device1 or Battery1.
fn apply_property(device: &mut Device, key: &str, value: &str) -> bool {
    let value = value.strip_prefix('<').and_then(|s| s.strip_suffix('>')).unwrap_or(value);
    match key {
        "Name" => device.name = util::string_value(value),
        "Address" => device.address = util::string_value(value),
        // BlueZ derives this from the Class of Device whenever there is one
        // and only falls back to the LE appearance otherwise, so `type`
        // describes a classic-seen device by its CoD.
        "Icon" => device.r#type = util::string_value(value),
        "Class" => device.classic = true,
        "Appearance" => device.le = true,
        "Percentage" => device.battery = value.parse::<i64>().unwrap_or(0).clamp(0, 255) as u8,
        "Connected" => device.connected = value == "true",
        // int16 dBm, written only from discovery reports and invalidated
        // when the session ends, so it says nothing about connection state.
        "RSSI" => device.signal_quality = value.parse::<i64>().ok().map(rssi_to_signal_quality),
        "Paired" => return value != "false", // false = drop the device
        _ => {},
    }
    true
}

fn walk_device(path: &str, interfaces: &str) -> Option<Device> {
    // We don't want adapter objects.
    if !path.contains("/dev_") {
        return None;
    }
    let mut device = Device::default();
    for (interface, props) in util::dict_entries(interfaces) {
        if !interface.contains(".Device") && !interface.contains(".Battery") {
            continue;
        }
        for (key, value) in util::dict_entries(&props) {
            if !apply_property(&mut device, &key, &value) {
                return None; // unpaired
            }
        }
    }
    Some(device)
}

fn detect(timeout_ms: i32) -> Result<Vec<Device>, &'static str> {
    // Only connected devices by default: skip the bus round trip when the
    // kernel reports none.
    let connected_count = connected_devices();
    if connected_count == 0 {
        return Ok(Vec::new());
    }

    static REPLY: OnceLock<Option<String>> = OnceLock::new();
    let reply = REPLY.get_or_init(|| {
        dbus::call_method_printed_on_bus(
            timeout_ms,
            1, // DBUS_BUS_SYSTEM
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
        )
    });
    let Some(reply) = reply else {
        return Err("Failed to call GetManagedObjects");
    };

    // gdbus-style arg-list parens around the dict.
    let inner = reply.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(reply);
    let mut devices = Vec::new();
    for (path, interfaces) in util::dict_entries(inner) {
        let path = util::unquote(&path);
        if let Some(device) = walk_device(&path, &interfaces)
            && device.connected
        {
            let mut device = device;
            if device.name.is_empty() {
                device.name = "Unknown Device".to_string();
            }
            devices.push(device);
            if devices.len() == connected_count as usize {
                break;
            }
        }
    }
    Ok(devices)
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let devices = detect(instance.processing_timeout).unwrap_or_default();
    if devices.is_empty() {
        // "No bluetooth devices found" is an error row, hidden by default.
        return Vec::new();
    }

    let percent = super::percent_config(instance.entry, crate::format::PercentModuleConfig { green: 50, yellow: 20, type_flags: 0 });
    let ctx = super::print_ctx(instance);
    let df = &instance.display_format;
    let percent_type_flags = if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };
    devices
        .iter()
        .enumerate()
        .map(|(index, device)| {
            let index = if devices.len() == 1 { 0 } else { index + 1 };
            let key = if index == 0 {
                "Bluetooth".to_string()
            } else {
                format!("{} {index}", instance.display_name("bluetooth"))
            };

            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let mut battery_num = String::new();
                if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                    crate::format::percent_append_num(&mut battery_num, device.battery as f64, percent, false, &ctx, df);
                }
                let mut battery_bar = String::new();
                if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                    crate::format::percent_append_bar(&mut battery_bar, device.battery as f64, percent, &ctx, df);
                }
                let mut signal_num = String::new();
                let mut signal_bar = String::new();
                if let Some(quality) = device.signal_quality {
                    if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                        crate::format::percent_append_num(&mut signal_num, quality, percent, false, &ctx, df);
                    }
                    if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                        crate::format::percent_append_bar(&mut signal_bar, quality, percent, &ctx, df);
                    }
                }
                let mut device_types = Vec::new();
                if device.classic {
                    device_types.push("Classic".to_string());
                }
                if device.le {
                    device_types.push("Low Energy".to_string());
                }
                let args = [
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&device.name) },
                    crate::format_args::FormatArg { name: "address", value: crate::format_args::ArgValue::Str(&device.address) },
                    crate::format_args::FormatArg { name: "type", value: crate::format_args::ArgValue::Str(&device.r#type) },
                    crate::format_args::FormatArg { name: "device-type", value: crate::format_args::ArgValue::List(&device_types) },
                    crate::format_args::FormatArg { name: "battery-percentage", value: crate::format_args::ArgValue::Str(&battery_num) },
                    crate::format_args::FormatArg { name: "battery-percentage-bar", value: crate::format_args::ArgValue::Str(&battery_bar) },
                    crate::format_args::FormatArg { name: "signal-quality", value: crate::format_args::ArgValue::Str(&signal_num) },
                    crate::format_args::FormatArg { name: "signal-quality-bar", value: crate::format_args::ArgValue::Str(&signal_bar) },
                    crate::format_args::FormatArg { name: "connected", value: crate::format_args::ArgValue::Bool(device.connected) },
                ];
                let value = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&key, value).with_index(index as u32);
            }
            // showBatteryLevel: the uint8_t battery's 0 means unknown.
            let show_battery = device.battery > 0 && device.battery <= 100;
            let mut value = String::new();
            if show_battery && percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                crate::format::percent_append_bar(&mut value, device.battery as f64, percent, &ctx, df);
            }
            if percent_type_flags & crate::format::percent_type::HIDE_OTHERS_BIT == 0 {
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(&device.name);
            }
            if show_battery && percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                if !value.is_empty() {
                    value.push(' ');
                }
                let parentheses = !value.is_empty();
                crate::format::percent_append_num(&mut value, device.battery as f64, percent, parentheses, &ctx, df);
            }
            if !device.connected {
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str("[disconnected]");
            }
            Row::new(&key, value).with_index(index as u32)
        })
        .collect()
}

/// ffGenerateBluetoothJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    match detect(instance.processing_timeout) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(devices) => {
            let mut arr = Json::Array(Vec::new());
            for device in &devices {
                let mut obj = Json::obj();
                obj.push("address", device.address.clone());
                obj.push("battery", device.battery as u64);
                obj.push("connected", device.connected);

                let mut device_types = Json::Array(Vec::new());
                if device.classic {
                    device_types.push_value("Classic");
                }
                if device.le {
                    device_types.push_value("Low Energy");
                }
                obj.push("deviceType", device_types);

                obj.push("name", device.name.clone());
                match device.signal_quality {
                    Some(quality) => obj.push("signalQuality", quality),
                    None => obj.push("signalQuality", Json::Null),
                }
                obj.push("type", device.r#type.clone());
                arr.push_value(obj);
            }
            JsonOutcome::Result(arr)
        },
    }
}

#[cfg(test)]
mod tests {
    use crate::util;

    #[test]
    fn maps_rssi_onto_quality() {
        assert_eq!(super::rssi_to_signal_quality(-30), 100.0);
        assert_eq!(super::rssi_to_signal_quality(-63), 74.0);
        assert_eq!(super::rssi_to_signal_quality(-100), 0.0);
        assert_eq!(super::rssi_to_signal_quality(-120), 0.0);
    }

    #[test]
    fn parses_a_managed_objects_walk() {
        let reply = "({'/org/bluez/hci0': {'org.bluez.Adapter1': {'Address': <'04:CF:4B:33:C5:C9'>}}, \
                     '/org/bluez/hci0/dev_03_21_8B_91_16_4D': {'org.bluez.Device1': {'Address': <'03:21:8B:91:16:4D'>, 'Name': <'JBL TUNE160BT'>, 'Connected': <true>, 'Class': <7078148>}, 'org.bluez.Battery1': {'Percentage': <100>}}})";
        let inner = reply.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(reply);
        let entries = util::dict_entries(inner);
        assert_eq!(entries.len(), 2);
        let (path, interfaces) = &entries[1];
        assert_eq!(util::unquote(path), "/org/bluez/hci0/dev_03_21_8B_91_16_4D");

        let mut device = super::Device::default();
        for (interface, props) in util::dict_entries(interfaces) {
            assert!(interface.contains(".Device") || interface.contains(".Battery"));
            for (key, value) in util::dict_entries(&props) {
                assert!(super::apply_property(&mut device, &key, &value));
            }
        }
        assert_eq!(device.name, "JBL TUNE160BT");
        assert!(device.connected);
        assert!(device.classic);
        assert!(!device.le);
        assert_eq!(device.battery, 100);
    }
}
