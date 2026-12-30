//! `physicaldisk` module: whole-disk devices from /sys/block, ported from
//! physicaldisk_linux.c. Zero-size entries (upstream's UNUSED hideType
//! default) are skipped; devices without a `device/` sysfs dir are Virtual.
//! The name is "vendor model" with the NVMe multi-namespace suffix, the
//! interconnect comes from the device symlink or the transport file.
//! Opt-in health data (config health=true) comes from udisks2 over the
//! system bus, like upstream 2.72: NVMe percent-used/available-spare and
//! critical warnings, ATA SMART failing state.

use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::Path;

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

const HDD: u8 = 1 << 0;
const SSD: u8 = 1 << 1;
const VIRTUAL: u8 = 1 << 2;
const FIXED: u8 = 1 << 3;
const REMOVABLE: u8 = 1 << 4;
const READWRITE: u8 = 1 << 5;
const READONLY: u8 = 1 << 6;
const UNUSED: u8 = 1 << 7;

/// FF_PHYSICALDISK_TEMP_UNSET; set only when the config asks for temp.
const TEMP_UNSET: f64 = f64::MIN;

/// Health sentinels (upstream FF_PHYSICALDISK_PERCENT_UNSET / WARNING_UNSET).
const PERCENT_UNSET: u8 = u8::MAX;
const WARNING_UNSET: u8 = u8::MAX;
const WARNING_FAILING: u8 = 1 << 6;
const WARNING_NAMES: [&str; 7] = [
    "spare below threshold",
    "temperature",
    "reliability degraded",
    "read-only",
    "backup failed",
    "pmr read-only",
    "failing",
];

/// Module options: temp off by default, tempConfig {50, 70}; health off
/// by default, percent {50, 20} (ffInitPhysicalDiskOptions).
pub(crate) struct PhysicalDiskOptions {
    temp: bool,
    temp_range: super::TempRange,
    health: bool,
    percent: crate::format::PercentModuleConfig,
}

impl PhysicalDiskOptions {
    fn from_instance(instance: &Instance) -> Self {
        let mut options = Self {
            temp: false,
            temp_range: super::TempRange { green: 50, yellow: 70 },
            health: false,
            percent: crate::format::PercentModuleConfig { green: 50, yellow: 20, type_flags: 0 },
        };
        let Some(entry) = instance.entry else {
            return options;
        };
        if let Some(value) = entry.get("temp") {
            options.temp = super::parse_temp(value, &mut options.temp_range);
        }
        options.health = entry.get("health").and_then(crate::jsonc::Value::as_bool).unwrap_or(false);
        options.percent = super::percent_config(Some(entry), options.percent);
        options
    }
}

#[derive(Default)]
struct Disk {
    name: String,
    interconnect: String,
    serial: String,
    dev_path: String,
    revision: String,
    type_bits: u8,
    size: u64,
    /// The UNSET sentinel unless the config asked for the temperature.
    temperature: f64,
    /// PERCENT_UNSET unless health detection filled them in.
    percent_used: u8,
    available_spare: u8,
    critical_warning: u8,
}

/// The first byte of a sysfs attribute; upstream reads exactly one char.
fn first_byte(dir: &Path, file: &str) -> Option<u8> {
    std::fs::read(dir.join(file)).ok()?.first().copied()
}

/// A right-trimmed sysfs string attribute.
fn attr_trimmed_right(dir: &Path, file: &str) -> Option<String> {
    let content = util::read_file(dir.join(file).to_str()?)?;
    Some(content.trim_end().to_string())
}

/// Scans `<dir>/hwmon<digits>/temp1_input` (millidegrees). The hwmon index
/// can be any number of digits (e.g. hwmon10 on drive-heavy systems).
fn detect_temp_from_hwmon_dir(dir: &Path) -> f64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return TEMP_UNSET;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else { continue };
        if !file_type.is_dir() && !file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(digits) = name.strip_prefix("hwmon") else { continue };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Some(content) = util::read_file(entry.path().join("temp1_input").to_str().unwrap_or(""))
            && let Ok(temp) = content.trim().parse::<f64>()
        {
            return if temp > 0.0 && temp < 10_000_000.0 { temp / 1000.0 } else { TEMP_UNSET };
        }
    }
    TEMP_UNSET
}

/// detectDiskTemp: NVMe controllers expose hwmonN directly under
/// /sys/block/<dev>/device; drivetemp (SATA/SAS) nests them under
/// /sys/block/<dev>/device/hwmon/hwmonN.
fn detect_disk_temp(device: &Path) -> f64 {
    let temp = detect_temp_from_hwmon_dir(device);
    if temp != TEMP_UNSET {
        return temp;
    }
    detect_temp_from_hwmon_dir(&device.join("hwmon"))
}

/// `/sys/block/dm-N/dm/name`: the name given to the device mapper (LVM
/// logical volume or LUKS container), with LVM's `--` unescaped to `-`.
fn detect_device_mapper_name(block_dir: &Path, dev_name: &str) -> String {
    if !dev_name.starts_with("dm-") || !dev_name.as_bytes().get(3).is_some_and(u8::is_ascii_digit) {
        return dev_name.to_string();
    }
    let Some(content) = util::read_file(block_dir.join("dm/name").to_str().unwrap_or("")) else {
        return dev_name.to_string();
    };
    let name = content.trim_end();
    if name.is_empty() {
        return dev_name.to_string();
    }
    let mut out = String::with_capacity(name.len());
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        out.push(bytes[i] as char);
        if bytes[i] == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            i += 1;
        }
        i += 1;
    }
    out
}

/// Linux dev_t encoding (glibc makedev for 64-bit).
fn makedev(major: u64, minor: u64) -> u64 {
    ((major & 0xfff) << 8)
        | (minor & 0xff)
        | ((minor & !0xff) << 12)
        | ((major & !0xfff) << 32)
}

fn detect_device_rdev(dev_name: &str) -> Option<u64> {
    let content = util::read_file(&format!("/sys/block/{dev_name}/dev"))?;
    let (major, minor) = content.trim().split_once(':')?;
    Some(makedev(major.parse().ok()?, minor.parse().ok()?))
}

fn match_virtual_disk_names(
    path: &mut String,
    root_len: usize,
    rdevs: &mut [Option<u64>],
    disks: &mut [Disk],
    depth: u8,
) {
    const MAX_DEPTH: u8 = 8;
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(&*path) else {
        return;
    };
    let path_len = path.len();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        path.push('/');
        path.push_str(&name);
        let Ok(meta) = std::fs::metadata(&*path) else {
            path.truncate(path_len);
            continue;
        };
        if meta.is_dir() {
            match_virtual_disk_names(path, root_len, rdevs, disks, depth + 1);
        } else if meta.file_type().is_block_device() {
            for (i, disk) in disks.iter_mut().enumerate() {
                let Some(rdev) = rdevs[i] else { continue };
                if rdev == meta.rdev() {
                    let unnamed = disk.type_bits & VIRTUAL != 0
                        && disk.name == disk.dev_path.strip_prefix("/dev/").unwrap_or(&disk.dev_path);
                    if unnamed {
                        disk.name = path[root_len + 1..].to_string();
                    }
                    rdevs[i] = None;
                    break;
                }
            }
        }
        path.truncate(path_len);
    }
}

fn detect_virtual_disk_names(disks: &mut [Disk]) {
    if disks.is_empty() {
        return;
    }
    let mut rdevs: Vec<Option<u64>> = vec![None; disks.len()];
    let mut any_unnamed = false;
    for (i, disk) in disks.iter().enumerate() {
        let unnamed = disk.type_bits & VIRTUAL != 0
            && disk.name == disk.dev_path.strip_prefix("/dev/").unwrap_or(&disk.dev_path);
        if unnamed {
            let dev_name = disk.dev_path.strip_prefix("/dev/").unwrap_or(&disk.dev_path);
            rdevs[i] = detect_device_rdev(dev_name);
            any_unnamed |= rdevs[i].is_some();
        }
    }
    if !any_unnamed {
        return;
    }
    let mut path = String::new();
    for root in ["/dev/mapper", "/dev/md", "/dev/zvol"] {
        path.clear();
        path.push_str(root);
        match_virtual_disk_names(&mut path, root.len(), &mut rdevs, disks, 0);
    }
}

/// The NVMe multi-namespace suffix: nvme0n1 on a drive with several
/// namespaces (nsid > 1, or a sibling nvme0n2) reports " - 1".
fn append_nvme_namespace_suffix(name: &mut String, dev_name: &str) {
    // sscanf(devName, "nvme%dn%d", &devid, &nsid) == 2
    let Some((devid, nsid)) = dev_name
        .strip_prefix("nvme")
        .and_then(|rest| rest.split_once('n'))
    else {
        return;
    };
    let (Ok(devid), Ok(nsid)) = (devid.parse::<u32>(), nsid.parse::<u32>()) else {
        return;
    };
    let multi_ns = nsid > 1 || Path::new(&format!("/dev/nvme{devid}n2")).exists();
    if multi_ns {
        name.push_str(&format!(" - {nsid}"));
    }
}

fn parse_physical_disk(block_dir: &Path, dev_name: &str, options: &PhysicalDiskOptions) -> Option<Disk> {
    let size = first_byte_read_u64(block_dir, "size").unwrap_or(0) * 512;

    // The UNUSED hideType is on by default.
    if size == 0 {
        return None;
    }

    let device = block_dir.join("device");
    let has_device = device.is_dir();

    let mut name = if has_device {
        let mut name = attr_trimmed_right(&device, "vendor").unwrap_or_default();
        if !name.is_empty() {
            name.push(' ');
        }
        name.push_str(&attr_trimmed_right(&device, "model").unwrap_or_default());
        if name.trim_end().is_empty() {
            detect_device_mapper_name(block_dir, dev_name)
        } else {
            name.trim_end().to_string()
        }
    } else {
        detect_device_mapper_name(block_dir, dev_name)
    };
    if dev_name.starts_with("nvme") {
        append_nvme_namespace_suffix(&mut name, dev_name);
    }

    let mut type_bits = 0u8;
    if !has_device {
        type_bits |= VIRTUAL;
    }

    let mut disk = Disk {
        name,
        dev_path: format!("/dev/{dev_name}"),
        type_bits,
        size,
        temperature: TEMP_UNSET,
        percent_used: PERCENT_UNSET,
        available_spare: PERCENT_UNSET,
        critical_warning: WARNING_UNSET,
        ..Disk::default()
    };

    let mut is_virtio = false;
    if has_device {
        if dev_name.starts_with("nvme") {
            disk.interconnect = "NVMe".to_string();
        } else if dev_name.starts_with("mmcblk") {
            disk.interconnect = "MMC".to_string();
        } else if let Ok(real) = std::fs::canonicalize(&device) {
            let real = real.to_string_lossy();
            if real.contains("/usb") {
                disk.interconnect = "USB".to_string();
            } else if real.contains("/ata") {
                disk.interconnect = "ATA".to_string();
            } else if real.contains("/scsi") {
                disk.interconnect = "SCSI".to_string();
            } else if real.contains("/nvme") {
                disk.interconnect = "NVMe".to_string();
            } else if real.contains("/virtio") {
                disk.interconnect = "VirtIO".to_string();
                is_virtio = true; // VirtIO devices are virtual, but we still want to report it
            } else if let Some(transport) = attr_trimmed_right(&device, "transport") {
                disk.interconnect = transport;
            }
        }
    } else {
        disk.interconnect = "Virtual".to_string();
    }

    if has_device && !is_virtio {
        if options.temp {
            disk.temperature = detect_disk_temp(&device);
        }

        // An unreadable rotational file keeps the '1' initializer: HDD.
        if first_byte(block_dir, "queue/rotational") != Some(b'0') {
            disk.type_bits |= HDD;
        } else {
            disk.type_bits |= SSD;
        }

        if let Some(serial) = util::read_file(device.join("serial").to_str().unwrap_or("")) {
            disk.serial = serial.trim().to_string();
        }

        if let Some(revision) = attr_trimmed_right(&device, "firmware_rev")
            .or_else(|| attr_trimmed_right(&device, "rev"))
        {
            disk.revision = revision;
        }

        // The temperature stays unset: --temp is not exposed by this CLI.
    }

    if first_byte(block_dir, "removable") == Some(b'1') {
        disk.type_bits |= REMOVABLE;
    } else if first_byte(block_dir, "removable").is_some() {
        disk.type_bits |= FIXED;
    }

    if first_byte(block_dir, "ro") == Some(b'1') {
        disk.type_bits |= READONLY;
    } else if first_byte(block_dir, "ro").is_some() {
        disk.type_bits |= READWRITE;
    }

    Some(disk)
}

/// strtoull over the first whitespace-terminated token of "size".
fn first_byte_read_u64(dir: &Path, file: &str) -> Option<u64> {
    let content = util::read_file(dir.join(file).to_str()?)?;
    content.split_whitespace().next()?.parse().ok()
}

/// NVMe critical-warning string to bit, like parseCriticalWarning.
fn parse_critical_warning(value: &crate::dbus::Value) -> u8 {
    let Some(items) = value.as_str_array() else {
        return WARNING_UNSET;
    };
    let mut result = 0u8;
    for item in &items {
        result |= match item.as_str() {
            "spare" => 1 << 0,
            "temperature" => 1 << 1,
            "degraded" => 1 << 2,
            "readonly" => 1 << 3,
            "volatile_mem" => 1 << 4,
            "pmr_readonly" => 1 << 5,
            _ => 0,
        };
    }
    result
}

/// detectNvmeHealth via udisks2 (system bus): SmartUpdated gate, critical
/// warning strings, then percent-used/available-spare attributes.
fn detect_nvme_health(timeout_ms: i32, disk: &mut Disk, drive_path: &str) {
    const IFACE: &str = "org.freedesktop.UDisks2.NVMe.Controller";
    let updated = crate::dbus::get_property_value_on_bus(
        timeout_ms,
        crate::dbus::DBUS_BUS_SYSTEM,
        "org.freedesktop.UDisks2",
        drive_path,
        IFACE,
        "SmartUpdated",
    )
    .and_then(|v| v.as_uint())
    .unwrap_or(0);
    if updated == 0 {
        return;
    }
    if let Some(warning) = crate::dbus::get_property_value_on_bus(
        timeout_ms,
        crate::dbus::DBUS_BUS_SYSTEM,
        "org.freedesktop.UDisks2",
        drive_path,
        IFACE,
        "SmartCriticalWarning",
    ) {
        disk.critical_warning = parse_critical_warning(&warning);
    }
    if let Some(attrs) = crate::dbus::call_method_values_on_bus(
        timeout_ms,
        crate::dbus::DBUS_BUS_SYSTEM,
        "org.freedesktop.UDisks2",
        drive_path,
        IFACE,
        "SmartGetAttributes",
        &["@a{sv} {}"],
    ) && let Some(dict) = attrs.first().and_then(|v| v.as_dict())
    {
        for (key, value) in dict {
            match key.as_str() {
                Some("percent_used") => {
                    if let Some(u) = value.as_uint() {
                        disk.percent_used = u.min(254) as u8;
                    }
                },
                Some("avail_spare") => {
                    if let Some(u) = value.as_uint() {
                        disk.available_spare = u.min(100) as u8;
                    }
                },
                _ => {},
            }
        }
    }
}

/// detectAtaHealth via udisks2: SmartUpdated gate plus SmartFailing.
fn detect_ata_health(timeout_ms: i32, disk: &mut Disk, drive_path: &str) {
    let Some(props) = crate::dbus::get_all_properties_on_bus(
        timeout_ms,
        crate::dbus::DBUS_BUS_SYSTEM,
        "org.freedesktop.UDisks2",
        drive_path,
        "org.freedesktop.UDisks2.Drive.Ata",
    ) else {
        return;
    };
    let find = |key: &str| {
        props
            .iter()
            .find(|(k, _)| k == &format!("'{key}'"))
            .map(|(_, v)| v.clone())
    };
    let updated: u64 = find("SmartUpdated").and_then(|v| v.parse().ok()).unwrap_or(0);
    if updated == 0 {
        return;
    }
    if disk.critical_warning == WARNING_UNSET {
        disk.critical_warning = 0;
    }
    if find("SmartFailing").as_deref() == Some("true") {
        disk.critical_warning |= WARNING_FAILING;
    }
}

/// detectHealth (upstream 2.72): per non-virtual device, resolve the
/// udisks2 drive object from its block device, then query NVMe or ATA
/// SMART health. Any failure leaves the unset sentinels in place.
fn detect_health(timeout_ms: i32, disks: &mut [Disk]) {
    if !crate::dbus::name_has_owner(timeout_ms, crate::dbus::DBUS_BUS_SYSTEM, "org.freedesktop.UDisks2") {
        return;
    }
    for disk in disks.iter_mut() {
        if disk.type_bits & VIRTUAL != 0 {
            continue;
        }
        let Some(dev) = disk.dev_path.strip_prefix("/dev/") else {
            continue;
        };
        let block_path = format!("/org/freedesktop/UDisks2/block_devices/{dev}");
        let Some(drive_path) = crate::dbus::get_property_string_on_bus(
            timeout_ms,
            crate::dbus::DBUS_BUS_SYSTEM,
            "org.freedesktop.UDisks2",
            &block_path,
            "org.freedesktop.UDisks2.Block",
            "Drive",
        ) else {
            continue;
        };
        if drive_path.len() <= 1 {
            continue;
        }
        if disk.dev_path.starts_with("/dev/nvme") {
            detect_nvme_health(timeout_ms, disk, &drive_path);
        } else {
            detect_ata_health(timeout_ms, disk, &drive_path);
        }
    }
}

/// ffDetectPhysicalDisk over /sys/block.
fn detect(timeout_ms: i32, options: &PhysicalDiskOptions) -> Result<Vec<Disk>, &'static str> {
    let Ok(entries) = std::fs::read_dir("/sys/block/") else {
        return Err("opendir(\"/sys/block/\") == nullptr");
    };

    let mut result = Vec::new();
    for entry in entries.flatten() {
        let dev_name = entry.file_name().to_string_lossy().into_owned();
        if dev_name.starts_with('.') {
            continue;
        }
        if let Some(disk) = parse_physical_disk(&entry.path(), &dev_name, options) {
            result.push(disk);
        }
    }
    detect_virtual_disk_names(&mut result);

    if options.health {
        detect_health(timeout_ms, &mut result);
    }
    Ok(result)
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let options = PhysicalDiskOptions::from_instance(instance);
    let ctx = super::print_ctx(instance);
    let Ok(mut result) = detect(instance.processing_timeout, &options) else {
        return Vec::new();
    };
    result.sort_by(|a, b| a.name.cmp(&b.name));

    result
        .iter()
        .enumerate()
        .map(|(i, dev)| {
            let key_name = if dev.name.is_empty() { &dev.dev_path } else { &dev.name };
            let physical_type = if dev.type_bits & VIRTUAL != 0 {
                "Virtual"
            } else if dev.type_bits & HDD != 0 {
                "HDD"
            } else if dev.type_bits & SSD != 0 {
                "SSD"
            } else {
                ""
            };
            let removable_type = if dev.type_bits & REMOVABLE != 0 {
                "Removable"
            } else if dev.type_bits & FIXED != 0 {
                "Fixed"
            } else {
                ""
            };
            let read_only_type = if dev.type_bits & READONLY != 0 { "Read-only" } else { "" };

            // Custom format (upstream FF_PRINT_FORMAT_CHECKED arg list,
            // including the 2.72 health args).
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let mut size_str = String::new();
                crate::format::size_append_num(&mut size_str, dev.size, &instance.display_format);
                let mut temp_str = String::new();
                crate::format::temps_append_num(
                    &mut temp_str,
                    dev.temperature,
                    crate::format::ColorRangeConfig {
                        green: options.temp_range.green,
                        yellow: options.temp_range.yellow,
                    },
                    &ctx,
                    &instance.display_format,
                );
                let health_value = if dev.percent_used >= 100 { 0.0 } else { 100.0 - f64::from(dev.percent_used) };
                let mut health_str = String::new();
                if dev.percent_used != PERCENT_UNSET {
                    crate::format::percent_append_num(&mut health_str, health_value, options.percent, false, &ctx, &instance.display_format);
                }
                let percent_used_str = if dev.percent_used != PERCENT_UNSET {
                    format!("{}%", dev.percent_used)
                } else {
                    String::new()
                };
                let spare_str = if dev.available_spare != PERCENT_UNSET {
                    format!("{}%", dev.available_spare)
                } else {
                    String::new()
                };
                let warnings: Vec<String> = if dev.critical_warning != WARNING_UNSET {
                    (0..7)
                        .filter(|i| dev.critical_warning & (1u8 << i) != 0)
                        .map(|i| WARNING_NAMES[i].to_string())
                        .collect()
                } else {
                    Vec::new()
                };
                let args = [
                    crate::format_args::FormatArg { name: "size", value: crate::format_args::ArgValue::Str(&size_str) },
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&dev.name) },
                    crate::format_args::FormatArg { name: "interconnect", value: crate::format_args::ArgValue::Str(&dev.interconnect) },
                    crate::format_args::FormatArg { name: "dev-path", value: crate::format_args::ArgValue::Str(&dev.dev_path) },
                    crate::format_args::FormatArg { name: "serial", value: crate::format_args::ArgValue::Str(&dev.serial) },
                    crate::format_args::FormatArg { name: "physical-type", value: crate::format_args::ArgValue::Str(physical_type) },
                    crate::format_args::FormatArg { name: "removable-type", value: crate::format_args::ArgValue::Str(removable_type) },
                    crate::format_args::FormatArg { name: "readonly-type", value: crate::format_args::ArgValue::Str(read_only_type) },
                    crate::format_args::FormatArg { name: "revision", value: crate::format_args::ArgValue::Str(&dev.revision) },
                    crate::format_args::FormatArg { name: "temperature", value: crate::format_args::ArgValue::Str(&temp_str) },
                    crate::format_args::FormatArg { name: "health", value: crate::format_args::ArgValue::Str(&health_str) },
                    crate::format_args::FormatArg { name: "percent-used", value: crate::format_args::ArgValue::Str(&percent_used_str) },
                    crate::format_args::FormatArg { name: "available-spare", value: crate::format_args::ArgValue::Str(&spare_str) },
                    crate::format_args::FormatArg { name: "critical-warning", value: crate::format_args::ArgValue::List(&warnings) },
                ];
                let rendered = crate::format_args::parse_format_string(format, &args, args.len() as u32, &crate::format_args::EngineEnv::new(instance));
                return Row::new(&format!("{} ({key_name})", instance.display_name("physicaldisk")), rendered)
                    .with_key_args(vec![
                        crate::modules::RowKeyArg::uint("index", crate::modules::numbered_index(i, result.len())),
                        crate::modules::RowKeyArg::text("name", dev.name.clone()),
                        crate::modules::RowKeyArg::text("dev-path", dev.dev_path.clone()),
                    ]);
            }

            let mut value = String::new();
            crate::format::size_append_num(&mut value, dev.size, &instance.display_format);
            if !physical_type.is_empty() || !removable_type.is_empty() || !read_only_type.is_empty()
            {
                value.push_str(" [");
                let mut first = true;
                for part in [physical_type, removable_type, read_only_type] {
                    if part.is_empty() {
                        continue;
                    }
                    if !first {
                        value.push_str(", ");
                    }
                    value.push_str(part);
                    first = false;
                }
                value.push(']');
            }

            if dev.temperature != TEMP_UNSET {
                if !value.is_empty() {
                    value.push_str(" - ");
                }
                crate::format::temps_append_num(
                    &mut value,
                    dev.temperature,
                    crate::format::ColorRangeConfig {
                        green: options.temp_range.green,
                        yellow: options.temp_range.yellow,
                    },
                    &ctx,
                    &instance.display_format,
                );
            }
            let percent_type_flags = if options.percent.type_flags == 0 {
                instance.display_format.percent_type
            } else {
                options.percent.type_flags
            };
            if dev.percent_used != PERCENT_UNSET
                && percent_type_flags & (crate::format::percent_type::NUM_BIT | crate::format::percent_type::BAR_BIT) != 0
            {
                value.push_str(" - Health ");
                let health = if dev.percent_used >= 100 { 0.0 } else { 100.0 - f64::from(dev.percent_used) };
                let has_bar = percent_type_flags & crate::format::percent_type::BAR_BIT != 0;
                if has_bar {
                    crate::format::percent_append_bar(&mut value, health, options.percent, &ctx, &instance.display_format);
                }
                if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                    if has_bar {
                        value.push(' ');
                    }
                    crate::format::percent_append_num(&mut value, health, options.percent, has_bar, &ctx, &instance.display_format);
                }
            }
            if dev.critical_warning != WARNING_UNSET {
                let mut separator = " - Warning: ";
                for (i, name) in WARNING_NAMES.iter().enumerate() {
                    if dev.critical_warning & (1u8 << i) != 0 {
                        value.push_str(separator);
                        value.push_str(name);
                        separator = ", ";
                    }
                }
            }
            Row::new(&format!("{} ({key_name})", instance.display_name("physicaldisk")), value)
                .with_key_args(vec![
                    crate::modules::RowKeyArg::uint("index", crate::modules::numbered_index(i, result.len())),
                    crate::modules::RowKeyArg::text("name", dev.name.clone()),
                    crate::modules::RowKeyArg::text("dev-path", dev.dev_path.clone()),
                ])
        })
        .collect()
}

/// ffGeneratePhysicalDiskJsonResult; unlike the text path it does not sort,
/// keeping the sysfs scan order.
pub fn json(instance: &Instance) -> JsonOutcome {
    let options = PhysicalDiskOptions::from_instance(instance);
    let Ok(result) = detect(instance.processing_timeout, &options) else {
        return JsonOutcome::Error("opendir(\"/sys/block/\") == nullptr".to_string());
    };

    let mut arr = Json::Array(Vec::new());
    for dev in &result {
        let mut obj = Json::obj();
        obj.push("name", dev.name.clone());
        obj.push("devPath", dev.dev_path.clone());
        obj.push("interconnect", dev.interconnect.clone());

        if dev.type_bits & VIRTUAL != 0 {
            obj.push("kind", "Virtual");
        } else if dev.type_bits & HDD != 0 {
            obj.push("kind", "HDD");
        } else if dev.type_bits & SSD != 0 {
            obj.push("kind", "SSD");
        } else {
            obj.push("kind", Json::Null);
        }

        obj.push("size", dev.size);
        obj.push("serial", dev.serial.clone());

        if dev.type_bits & REMOVABLE != 0 {
            obj.push("removable", true);
        } else if dev.type_bits & FIXED != 0 {
            obj.push("removable", false);
        } else {
            obj.push("removable", Json::Null);
        }

        if dev.type_bits & READONLY != 0 {
            obj.push("readOnly", true);
        } else if dev.type_bits & READWRITE != 0 {
            obj.push("readOnly", false);
        } else {
            obj.push("readOnly", Json::Null);
        }

        obj.push("unknown", dev.type_bits & UNUSED != 0);
        obj.push("revision", dev.revision.clone());

        if dev.temperature != TEMP_UNSET {
            obj.push("temperature", dev.temperature);
        } else {
            obj.push("temperature", Json::Null);
        }

        if dev.percent_used != PERCENT_UNSET {
            obj.push("percentUsed", u64::from(dev.percent_used));
        } else {
            obj.push("percentUsed", Json::Null);
        }
        if dev.available_spare != PERCENT_UNSET {
            obj.push("availableSpare", u64::from(dev.available_spare));
        } else {
            obj.push("availableSpare", Json::Null);
        }
        if dev.critical_warning != WARNING_UNSET {
            let mut warnings = Json::Array(Vec::new());
            for (i, name) in WARNING_NAMES.iter().enumerate() {
                if dev.critical_warning & (1u8 << i) != 0 {
                    warnings.push_value(*name);
                }
            }
            obj.push("criticalWarning", warnings);
        } else {
            obj.push("criticalWarning", Json::Null);
        }
        arr.push_value(obj);
    }
    JsonOutcome::Result(arr)
}

#[cfg(test)]
mod tests {
    #[test]
    fn nvme_suffix_only_for_multi_namespace() {
        // nsid 1 without a sibling namespace: no suffix.
        let mut name = String::new();
        super::append_nvme_namespace_suffix(&mut name, "nvme9n1");
        assert_eq!(name, "");

        // nsid > 1 always suffixed, even without a sibling check.
        let mut name = String::new();
        super::append_nvme_namespace_suffix(&mut name, "nvme0n3");
        assert_eq!(name, " - 3");
    }
}
