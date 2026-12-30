//! `gpu` module: GPUs from /sys/class/drm (DRM cards) with the
//! /sys/bus/pci/devices fallback, ported from detection/gpu/gpu_linux.c and
//! gpu_pci.c. Names come from pci.ids (bracket content preferred), types
//! from the vendor heuristics. The driver-specific backends (NVML etc.) and
//! the Vulkan/OpenCL/EGL/OpenGL fallbacks are not ported: they need shared
//! libraries and only run when native detection finds nothing.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

#[path = "gpu_nvml.rs"]
mod gpu_nvml;
#[cfg(target_os = "linux")]
#[path = "gpu_aurora.rs"]
mod gpu_aurora;

const PCI_IDS_PATHS: &[&str] = &[
    "/usr/share/hwdata/pci.ids",
    "/usr/share/misc/pci.ids",
    "/usr/local/share/hwdata/pci.ids",
];

// FF_GPU_TYPE values.
pub(crate) const GPU_TYPE_UNKNOWN: u8 = 0;
pub(crate) const GPU_TYPE_INTEGRATED: u8 = 1;
pub(crate) const GPU_TYPE_DISCRETE: u8 = 2;

/// ffGPUPciAddr2Id.
const fn pci_addr_to_id(domain: u64, bus: u64, device: u64, function: u64) -> u64 {
    (domain << 16) | (bus << 8) | (device << 3) | function
}

/// ffGPUGetVendorString: the short vendor name for a PCI vendor id.
pub(crate) const fn vendor_string(vendor_id: u16) -> Option<&'static str> {
    Some(match vendor_id {
        0x106b => "Apple",
        0x1002 | 0x1022 | 0x1dd8 => "AMD",
        0x8086 | 0x8087 | 0x03e7 => "Intel",
        0x0955 | 0x10de | 0x12d2 => "NVIDIA",
        0x1ed5 => "Moore Threads",
        0x17cb | 0x5143 => "Qualcomm",
        0x14c3 => "MTK",
        0x15ad => "VMware",
        0x1af4 => "RedHat",
        0x1ab8 => "Parallels",
        0x1414 => "Microsoft",
        0x108e => "Oracle",
        0x182f | 0x14e4 => "Broadcom",
        0x0014 => "Loongson",
        0x0731 => "Jingjia Micro",
        0x19e5 => "Huawei",
        0x1d17 => "Zhaoxin",
        0x1234 => "QEMU",
        _ => return None,
    })
}

pub struct GpuResult {
    pub index: Option<u32>,
    pub core_count: Option<i32>,
    pub core_usage: Option<f64>,
    pub dedicated_total: Option<u64>,
    pub dedicated_used: Option<u64>,
    pub shared_total: Option<u64>,
    pub shared_used: Option<u64>,
    /// Empty means null in the JSON result.
    pub memory_type: String,
    pub driver: String,
    pub name: String,
    pub temperature: Option<f64>,
    pub gpu_type: u8,
    pub vendor: String,
    pub platform_api: String,
    /// 0 means unset (FF_GPU_FREQUENCY_UNSET).
    pub frequency: u32,
    pub device_id: u64,
    /// (gen, lanes) for max and current; all-zero means unset.
    pub pcie_max: (u16, u16),
    pub pcie_curr: (u16, u16),
}

impl Default for GpuResult {
    fn default() -> Self {
        Self {
            index: None,
            core_count: None,
            core_usage: None,
            dedicated_total: None,
            dedicated_used: None,
            shared_total: None,
            shared_used: None,
            memory_type: String::new(),
            driver: String::new(),
            name: String::new(),
            temperature: None,
            gpu_type: GPU_TYPE_UNKNOWN,
            vendor: String::new(),
            platform_api: String::new(),
            frequency: 0,
            device_id: 0,
            pcie_max: (0, 0),
            pcie_curr: (0, 0),
        }
    }
}

/// detectDriverFromSysfs: the driver symlink's basename, with the nvidia
/// open/proprietary remark and the module version appended.
fn detect_driver(device_dir: &std::path::Path, driver: &mut String) {
    let Ok(target) = std::fs::read_link(device_dir.join("driver")) else {
        return;
    };
    *driver = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    if driver == "nvidia"
        && let Some(version) = util::read_file("/proc/driver/nvidia/version")
    {
        if version.contains(" Open ") {
            driver.push_str(" (open source)");
        } else {
            driver.push_str(" (proprietary)");
        }
    }

    if let Some(version) = util::read_trimmed_in(device_dir, "driver/module/version") {
        driver.push(' ');
        driver.push_str(version.trim_end());
    } else if driver == "zx"
        && let Some(version) = util::read_trimmed_in(device_dir, "zx_info/driver_version")
    {
        driver.push(' ');
        driver.push_str(version.trim_end());
    }
}

/// The pci.ids lookup: vendor name (only fills an empty vendor), then the
/// device line with its bracket content preferred.
fn fill_vendor_and_name(gpu: &mut GpuResult, subclass: u8, vendor_id: u16, device_id: u16) {
    let Some(content) = PCI_IDS_PATHS.iter().find_map(|path| util::read_file(path)) else {
        return;
    };

    let needle = format!("\n{vendor_id:04x}  ");
    let Some(start) = content.find(&needle) else {
        return;
    };
    let start = start + needle.len();
    let vendor_end = content[start..].find('\n').map(|pos| start + pos).unwrap_or(content.len());

    if gpu.vendor.is_empty() {
        gpu.vendor = content[start..vendor_end].to_string();
    }

    // Device lines are `\tXXXX  name`; ids only grow inside the block, so
    // the walk stops at the first id greater than ours.
    let device_key = format!("{device_id:04x}");
    let mut rest = &content[vendor_end + 1..];
    while rest.starts_with('\t') || rest.starts_with('#') {
        let line_end = rest.find('\n').map(|pos| pos + 1).unwrap_or(rest.len());
        let line = &rest[..line_end];
        if line.starts_with('\t') && line.len() >= 8 {
            let id = &line[1..5];
            if id.as_bytes() > device_key.as_bytes() {
                break;
            }
            if id == device_key && line.as_bytes()[5] == b' ' && line.as_bytes()[6] == b' ' {
                let name = &line[7..line.len().saturating_sub(1)];
                if name.ends_with(']')
                    && let Some(opening) = name.rfind('[')
                {
                    let inner = &name[opening + 1..name.len() - 1];
                    if !inner.is_empty() {
                        gpu.name = inner.to_string();
                    }
                }
                if gpu.name.is_empty() {
                    gpu.name = name.to_string();
                }
                break;
            }
        }
        rest = &rest[line_end..];
    }

    if gpu.name.is_empty() {
        let subclass_str = match subclass {
            0 => " (VGA compatible)",
            1 => " (XGA compatible)",
            2 => " (3D)",
            _ => "",
        };
        gpu.name = format!(
            "{} Device {device_id:04X}{subclass_str}",
            if gpu.vendor.is_empty() { "Unknown" } else { &gpu.vendor }
        );
    }
}

/// ffStrbufDecodeHexEscapeSequences: decode \xHH escapes (udev escapes
/// characters that are not allowed in property values).
fn decode_hex_escape_sequences(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 3 < bytes.len()
            && bytes[i] == b'\\'
            && bytes[i + 1] == b'x'
            && let Ok(byte) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 2..i + 4]).unwrap_or(""), 16)
        {
            out.push(byte);
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// parseModelName (upstream 2.72): the first matching property line, hex-
/// decoded, trimmed, bracket content preferred, optional NVIDIA prefix
/// stripped for the driver file.
fn parse_model_name(data: &str, key: &str, strip_vendor_prefix: bool) -> Option<String> {
    let raw = data.lines().find_map(|line| util::parse_prop_line(line, key))?;
    if raw.is_empty() {
        return None;
    }
    let mut name = decode_hex_escape_sequences(raw).trim_matches([' ', '\t']).to_string();
    // hwdb names are `Codename [Marketing Name]`; like pci.ids, prefer
    // the bracket content.
    if name.len() > 1
        && name.ends_with(']')
        && let Some(opening) = name[..name.len() - 1].rfind('[')
    {
        name = name[opening + 1..name.len() - 1].to_string();
    }
    // The NVIDIA driver repeats the vendor in its Model line; dropping it
    // keeps the pci.ids shape and lets the type heuristic see the family.
    if strip_vendor_prefix && name.get(..7).is_some_and(|head| head.eq_ignore_ascii_case("NVIDIA ")) {
        name = name[7..].to_string();
    }
    let name = name.trim_matches([' ', '\t']).to_string();
    if name.is_empty() { None } else { Some(name) }
}

fn name_from_file(path: &str, key: &str, strip_vendor_prefix: bool) -> Option<String> {
    let data = util::read_file(path)?;
    parse_model_name(&data, key, strip_vendor_prefix)
}

/// resolveNameFromFiles (upstream 2.72): the NVIDIA driver's own Model
/// line first (only `Model:` is read; the sibling `power` file goes
/// through the RM and can wake a GPU in runtime D3), then udev's hwdb
/// ID_MODEL_FROM_DATABASE. The driver/udev already resolved the name at
/// probe/boot time.
fn resolve_name_from_files(pci_path: &str, is_nvidia: bool) -> Option<String> {
    if is_nvidia {
        let path = format!("/proc/driver/nvidia/gpus/{pci_path}/information");
        if let Some(name) = name_from_file(&path, "Model:", true) {
            return Some(name);
        }
    }
    let path = format!("/run/udev/data/+pci:{pci_path}");
    name_from_file(&path, "E:ID_MODEL_FROM_DATABASE=", false)
}
/// ffGPUDetectTypeByVendorAndName: the vendor/name heuristics for GPUs the
/// specific detectors left unknown.
fn detect_type_by_vendor_and_name(gpu: &mut GpuResult) {
    if gpu.gpu_type != GPU_TYPE_UNKNOWN {
        return;
    }
    match gpu.vendor.as_str() {
        "NVIDIA" => {
            let lowered = gpu.name.to_ascii_lowercase();
            if ["geforce", "quadro", "tesla"]
                .iter()
                .any(|prefix| lowered.starts_with(prefix))
            {
                gpu.gpu_type = GPU_TYPE_DISCRETE;
            }
        },
        "Moore Threads" => {
            if gpu.name.to_ascii_lowercase().starts_with("mtt ") {
                gpu.gpu_type = GPU_TYPE_DISCRETE;
            }
        },
        "Intel" => {
            gpu.gpu_type = if gpu.device_id == pci_addr_to_id(0, 0, 2, 0) {
                GPU_TYPE_INTEGRATED
            } else {
                GPU_TYPE_DISCRETE
            };
        },
        "VMware" | "Parallels" | "RedHat" => gpu.gpu_type = GPU_TYPE_INTEGRATED,
        _ => {},
    }
}

/// detectGpuTempFromHwmon: scan every hwmonN directory for the first
/// plausible reading in `0 < value <= 200000` millidegrees Celsius; a
/// suspended or broken chip must not mask a valid sensor.
fn detect_gpu_temp_from_hwmon(device_dir: &std::path::Path, file_name: &str) -> Option<f64> {
    let entries = std::fs::read_dir(device_dir.join("hwmon")).ok()?;
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if let Some(value) = util::read_trimmed_in(&entry.path(), file_name) {
            let value: u64 = value.trim().parse().unwrap_or(0);
            if value > 0 && value <= 200000 {
                return Some(value as f64 / 1000.0);
            }
        }
    }
    None
}

/// pciDetectIntelSpecific: the address-based type, the current max
/// frequency and, with `temp`, the hwmon temperature (temp2_input on Xe).
fn pci_detect_intel_specific(
    gpu: &mut GpuResult,
    device_dir: &std::path::Path,
    drm_key: Option<&str>,
    options: &GpuOptions,
) {
    gpu.gpu_type = if gpu.device_id == pci_addr_to_id(0, 0, 2, 0) {
        GPU_TYPE_INTEGRATED
    } else {
        GPU_TYPE_DISCRETE
    };

    let Some(drm_key) = drm_key else {
        return;
    };
    let path = if gpu.driver == "xe" {
        device_dir.join("tile0/gt0/freq0/max_freq")
    } else {
        device_dir.join(format!("drm/{drm_key}/gt_max_freq_mhz"))
    };
    if let Some(value) = util::read_trimmed_in(&path, "") {
        gpu.frequency = value.trim().parse().unwrap_or(0);
    }

    if options.temp {
        let input = if gpu.driver == "xe" { "temp2_input" } else { "temp1_input" };
        if let Some(temp) = detect_gpu_temp_from_hwmon(device_dir, input) {
            gpu.temperature = Some(temp);
        }
    }
}

/// pciDetectTempGeneral: scan hwmon directories for a plausible temp1_input.
fn pci_detect_temp_general(gpu: &mut GpuResult, device_dir: &std::path::Path) {
    if let Some(temp) = detect_gpu_temp_from_hwmon(device_dir, "temp1_input") {
        gpu.temperature = Some(temp);
    }
}

/// pcieLinkSpeedToGen over the sysfs speed strings ("16 GT/s" etc.).
fn pcie_link_speed_to_gen(text: &str) -> u16 {
    // The kernel writes "8 GT/s"; ffStrbufToSInt stops at the space.
    let speed: i64 = text
        .split([' ', 'G'])
        .next()
        .and_then(|head| head.parse().ok())
        .unwrap_or(0);
    if speed >= 64 {
        6
    } else if speed >= 32 {
        5
    } else if speed >= 16 {
        4
    } else if speed >= 8 {
        3
    } else if speed >= 5 {
        2
    } else if speed >= 2 {
        1
    } else {
        0
    }
}

/// pcieWidthToLanes: the raw width; 255 means unknown upstream.
fn pcie_width_to_lanes(text: &str) -> u16 {
    let width: i64 = text.trim().parse().unwrap_or(0);
    if width > 0 && width < 255 {
        width as u16
    } else {
        0
    }
}

/// pciDetectAmdSpecific: the APU check via in1_input; the hwmon temperature
/// needs `temp` and the memory accounting needs `driverSpecific`.
fn pci_detect_amd_specific(gpu: &mut GpuResult, device_dir: &std::path::Path, options: &GpuOptions) {
    if !device_dir.join("hwmon").exists() {
        return;
    }
    if gpu.driver != "amdgpu" {
        return;
    }
    if device_dir.join("hwmon/in1_input").exists() {
        gpu.gpu_type = GPU_TYPE_INTEGRATED;
    } else {
        gpu.gpu_type = GPU_TYPE_DISCRETE;
    }

    if options.temp {
        pci_detect_temp_general(gpu, device_dir);
    }

    if options.driver_specific {
        // Not `mem_info_vis_vram_*`: the CPU only sees 256 MiB of the VRAM without Resizable BAR
        let total = util::read_trimmed_in(device_dir, "mem_info_vram_total")
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(0);
        if total > 0 {
            if gpu.gpu_type == GPU_TYPE_DISCRETE {
                gpu.dedicated_total = Some(total);
            } else {
                gpu.shared_total = Some(total);
            }
            let used = util::read_trimmed_in(device_dir, "mem_info_vram_used")
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or(0);
            if used > 0 {
                if gpu.gpu_type == GPU_TYPE_DISCRETE {
                    gpu.dedicated_used = Some(used);
                } else {
                    gpu.shared_used = Some(used);
                }
            }
        }
        if let Some(value) = util::read_trimmed_in(device_dir, "gpu_busy_percent")
            && let Ok(busy) = value.trim().parse::<u64>()
            && busy <= 100
        {
            gpu.core_usage = Some(busy as f64);
        }
    }
}

/// detectPci: one display-class PCI device from its modalias.
fn detect_pci(
    gpus: &mut Vec<GpuResult>,
    modalias: &str,
    device_dir: &std::path::Path,
    mut drm_key: Option<String>,
    options: &GpuOptions,
) {
    // v%8xd%8xsv%8xsd%8xbc%2xsc%2x
    let Some(rest) = modalias.strip_prefix("pci:v") else {
        return;
    };
    fn take_hex(text: &str, width: usize) -> Option<(u32, &str)> {
        let value = text.get(..width)?;
        let value = u32::from_str_radix(value, 16).ok()?;
        Some((value, &text[width..]))
    }

    let Some((vendor_id, rest)) = take_hex(rest, 8) else { return };
    let Some(rest) = rest.strip_prefix('d') else { return };
    let Some((device_id, rest)) = take_hex(rest, 8) else { return };
    let Some(rest) = rest.strip_prefix("sv") else { return };
    let Some((_sub_vendor, rest)) = take_hex(rest, 8) else { return };
    let Some(rest) = rest.strip_prefix("sd") else { return };
    let Some((_sub_device, rest)) = take_hex(rest, 8) else { return };
    let Some(rest) = rest.strip_prefix("bc") else { return };
    let Some((class_id, rest)) = take_hex(rest, 2) else { return };
    let Some(rest) = rest.strip_prefix("sc") else { return };
    let Some((subclass_id, _)) = take_hex(rest, 2) else { return };
    let class_id = class_id as u8;
    let subclass_id = subclass_id as u8;

    if class_id != 0x03 {
        return; // Not a GPU device
    }

    let pci_addr = device_dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut parts = pci_addr.split([':', '.']);
    let Some(domain) = parts.next().and_then(|v| u64::from_str_radix(v, 16).ok()) else { return };
    let Some(bus) = parts.next().and_then(|v| u64::from_str_radix(v, 16).ok()) else { return };
    let Some(device) = parts.next().and_then(|v| u64::from_str_radix(v, 16).ok()) else { return };
    let Some(function) = parts.next().and_then(|v| u64::from_str_radix(v, 16).ok()) else { return };

    if function > 0 && subclass_id == 0x80 {
        return; // Likely an auxiliary display controller (#2034)
    }

    let mut gpu = GpuResult {
        vendor: vendor_string(vendor_id as u16).unwrap_or("").to_string(),
        device_id: pci_addr_to_id(domain, bus, device, function),
        ..GpuResult::default()
    };

    if drm_key.is_none() {
        // The PCI fallback looks for a DRM card under the device dir.
        if let Ok(entries) = std::fs::read_dir(device_dir.join("drm")) {
            for entry in entries.flatten() {
                let entry_name = entry.file_name();
                let entry_name = entry_name.to_string_lossy();
                if entry_name.starts_with("card") {
                    drm_key = Some(entry_name.into_owned());
                    break;
                }
            }
        }
    }
    if let Some(drm_key) = &drm_key {
        gpu.platform_api = format!("DRM ({drm_key})");
    }

    detect_driver(device_dir, &mut gpu.driver);

    match gpu.vendor.as_str() {
        "AMD" => pci_detect_amd_specific(&mut gpu, device_dir, options),
        "Intel" => pci_detect_intel_specific(&mut gpu, device_dir, drm_key.as_deref(), options),
        "NVIDIA" if gpu.driver == "nouveau" => {
            // pciDetectTempGeneral: the first hwmon dir's temp1_input.
            if options.temp {
                pci_detect_temp_general(&mut gpu, device_dir);
            }
            // The nouveau ioctl getparams (memory/core count) need
            // --driver-specific; the nouveau_drm.h constants are not
            // available to this port, so that branch stays unported.
        },
        "Zhaoxin" if gpu.driver.starts_with("zx") => {
            if options.temp {
                pci_detect_temp_general(&mut gpu, device_dir);
            }
            gpu.gpu_type = GPU_TYPE_INTEGRATED;
            if let Some(value) = util::read_trimmed_in(device_dir, "zx_info/eclk") {
                gpu.frequency = value.trim().parse().unwrap_or(0);
            }
        },
        // ffGPUDetectDriverSpecific: on Linux only NVIDIA (NVML) and
        // Mthreads (mtml) have driver backends.
        _ if gpu.vendor == "NVIDIA" && (options.temp || options.driver_specific) => {
            gpu_nvml::detect(&mut gpu, (domain, bus, device, function), options.temp, options.driver_specific);
        },
        _ => {},
    }

    // The driverSpecific PCIe link reads, upstream's max/current_link_*.
    if options.driver_specific && gpu.pcie_max.0 == 0 {
        if let Some(speed) = util::read_trimmed_in(device_dir, "max_link_speed") {
            gpu.pcie_max.0 = pcie_link_speed_to_gen(&speed);
        }
        if gpu.pcie_max.0 != 0
            && let Some(width) = util::read_trimmed_in(device_dir, "max_link_width")
        {
            gpu.pcie_max.1 = pcie_width_to_lanes(&width);
        }
        if let Some(speed) = util::read_trimmed_in(device_dir, "current_link_speed") {
            gpu.pcie_curr.0 = pcie_link_speed_to_gen(&speed);
        }
        if gpu.pcie_curr.0 != 0
            && let Some(width) = util::read_trimmed_in(device_dir, "current_link_width")
        {
            gpu.pcie_curr.1 = pcie_width_to_lanes(&width);
        }
    }

    if gpu.name.is_empty() {
        // Upstream 2.72: stop at the first hit; unknown vendors are left
        // to pci.ids, which also fills in `vendor`.
        let resolved = if gpu.vendor.is_empty() { None } else { resolve_name_from_files(&pci_addr, gpu.vendor == "NVIDIA") };
        match resolved {
            Some(name) => gpu.name = name,
            None => fill_vendor_and_name(&mut gpu, subclass_id, vendor_id as u16, device_id as u16),
        }
    }
    detect_type_by_vendor_and_name(&mut gpu);

    gpus.push(gpu);
}

/// detectOf: Open Firmware GPU modalias (`of:NgpuT...Cvendor,modelC...`).
fn detect_of(
    gpus: &mut Vec<GpuResult>,
    modalias: &str,
    device_dir: &std::path::Path,
    drm_key: &str,
    _options: &GpuOptions,
) {
    let Some(rest) = modalias.strip_prefix("of:") else {
        return;
    };
    let Some(after_prefix) = rest.strip_prefix("NgpuT") else {
        return;
    };
    let Some(c_pos) = after_prefix.find('C') else {
        return;
    };
    let compatible_part = &after_prefix[c_pos + 1..];
    let compatible = compatible_part.split('C').next().unwrap_or(compatible_part);
    if compatible.is_empty() {
        return;
    }
    let compatible = &compatible[..compatible.len().min(255)];
    let (vendor_part, model_part) = match compatible.find(',') {
        Some(index) => (Some(&compatible[..index]), Some(&compatible[index + 1..])),
        None => (None, None),
    };
    let mut gpu = GpuResult {
        platform_api: format!("DRM ({drm_key})"),
        gpu_type: GPU_TYPE_INTEGRATED,
        ..GpuResult::default()
    };
    detect_driver(device_dir, &mut gpu.driver);

    #[cfg(target_arch = "aarch64")]
    {
        let name = model_part.unwrap_or(compatible);
        if gpu.driver == "asahi" || gpu.driver == "aurora" {
            if let Some(code) = name.strip_prefix("agx-t").and_then(|digits| digits.parse::<u64>().ok()) {
                gpu.device_id = code;
                if let Some(chip) = crate::modules::cpu::apple_code_to_name(code as u32) {
                    gpu.name = chip.to_string();
                }
            }
            gpu.vendor = "Apple".to_string();
            if let Some(temp) = util::macsmc_detect_temperature("/sys/class/hwmon", true) {
                gpu.temperature = Some(temp);
            }
        } else if gpu.driver == "drm_aurora" {
            if let Some(code) = name.strip_prefix("agx-t").and_then(|digits| digits.parse::<u64>().ok()) {
                gpu.device_id = code;
                if let Some(chip) = crate::modules::cpu::apple_code_to_name(code as u32) {
                    gpu.name = chip.to_string();
                }
            }
            gpu.vendor = "Apple".to_string();
            #[cfg(target_os = "linux")]
            {
                let render_path = format!("/dev/dri/{drm_key}");
                let _ = gpu_aurora::detect(&mut gpu, &render_path);
            }
            if let Some(temp) = util::macsmc_detect_temperature("/sys/class/hwmon", true) {
                gpu.temperature = Some(temp);
            }
        }
    }

    if gpu.name.is_empty() {
        gpu.name = model_part.unwrap_or(compatible).trim_end().to_string();
    }
    if gpu.vendor.is_empty()
        && let Some(vendor) = vendor_part
    {
        if vendor == "brcm" {
            gpu.vendor = "Broadcom".to_string();
        } else {
            let mut chars = vendor.chars();
            gpu.vendor = match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            };
        }
    }
    gpus.push(gpu);
}

/// drmDetectGPUs: the DRM card directories.
fn detect_drm(gpus: &mut Vec<GpuResult>, options: &GpuOptions) -> Result<(), &'static str> {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return Err("Failed to open `/sys/class/drm/`");
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("card") || name[4..].contains('-') {
            continue;
        }
        let device_dir = entry.path().join("device");
        let Some(modalias) = util::read_trimmed_in(&device_dir, "modalias") else {
            continue;
        };
        if modalias.starts_with("pci:") {
            detect_pci(gpus, &modalias, &device_dir, Some(name.into_owned()), options);
        } else if modalias.starts_with("of:") {
            detect_of(gpus, &modalias, &device_dir, &name, options);
        }
    }
    Ok(())
}

/// pciDetectGPUs: every PCI device, without a DRM key until the device dir
/// exposes one.
fn detect_pci_bus(gpus: &mut Vec<GpuResult>, options: &GpuOptions) -> Result<(), &'static str> {
    let Ok(entries) = std::fs::read_dir("/sys/bus/pci/devices/") else {
        return Err("Failed to open `/sys/bus/pci/devices/`");
    };
    for entry in entries.flatten() {
        let device_dir = entry.path();
        let Some(modalias) = util::read_trimmed_in(&device_dir, "modalias") else {
            continue;
        };
        if modalias.starts_with("pci:") {
            detect_pci(gpus, &modalias, &device_dir, None, options);
        }
    }
    Ok(())
}

/// The FFGPUOptions our rendering and detection consume: the JSON config's
/// `temp` and `driverSpecific` booleans, plus the shared green/yellow
/// temperature thresholds.
#[derive(Default)]
pub struct GpuOptions {
    pub temp: bool,
    pub driver_specific: bool,
    pub temp_range: super::TempRange,
}

impl GpuOptions {
    fn from_instance(instance: &Instance) -> Self {
        let mut options = Self::default();
        let Some(entry) = instance.entry else {
            return options;
        };
        if let Some(value) = entry.get("temp") {
            options.temp = super::parse_temp(value, &mut options.temp_range);
        }
        options.driver_specific = entry
            .get("driverSpecific")
            .and_then(crate::jsonc::Value::as_bool)
            .unwrap_or(false);
        options
    }
}

/// ffDetectGPU: WSL2's /dev/dxg first (an exact no-op off WSL), then the
/// DRM cards, then the whole PCI bus. The Vulkan/OpenCL/EGL/OpenGL
/// fallbacks need shared libraries and are not ported.
pub fn detect(options: &GpuOptions) -> Result<Vec<GpuResult>, &'static str> {
    let mut gpus = Vec::new();

    // ffGPUDetectWsl2 fails fast without /dev/dxg.
    if std::path::Path::new("/dev/dxg").exists() {
        return Err("Failed to enumerate adapters with D3DKMTEnumAdapters2");
    }

    detect_drm(&mut gpus, options)?;
    if gpus.is_empty() {
        detect_pci_bus(&mut gpus, options)?;
    }
    if gpus.is_empty() {
        return Err("GPU detection failed");
    }
    Ok(gpus)
}

/// The text value: "{vendor} {name}", the vendor dropped when the name
/// already starts with it, plus the temp/memory blocks and the [type] tag.
/// The vmem sizes hide under --percent-type hide-others; the percent num
/// joins with ", " and the bar with " ".
fn item_value(
    gpu: &GpuResult,
    temp_range: super::TempRange,
    percent: crate::format::PercentModuleConfig,
    ctx: &crate::format::PrintCtx,
    df: &crate::format::DisplayFormat,
) -> String {
    let percent_type_flags =
        if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };
    let mut value = String::new();
    if !gpu.vendor.is_empty() && !gpu.name.to_ascii_lowercase().starts_with(&gpu.vendor.to_ascii_lowercase()) {
        value.push_str(&gpu.vendor);
        value.push(' ');
    }
    value.push_str(&gpu.name);
    if let Some(core_count) = gpu.core_count {
        value.push_str(&format!(" ({core_count})"));
    }
    if gpu.frequency > 0 {
        value.push_str(" @ ");
        crate::format::freq_append_num(&mut value, gpu.frequency, df);
    }
    if let Some(temperature) = gpu.temperature {
        value.push_str(" - ");
        crate::format::temps_append_num(
            &mut value,
            temperature,
            crate::format::ColorRangeConfig { green: temp_range.green, yellow: temp_range.yellow },
            ctx,
            df,
        );
    }
    // The dedicated memory block: percent thresholds {50, 80}.
    if let Some(total) = gpu.dedicated_total
        && total != 0
    {
        let mut memory = String::new();
        if percent_type_flags & crate::format::percent_type::HIDE_OTHERS_BIT == 0 {
            if let Some(used) = gpu.dedicated_used {
                crate::format::size_append_num(&mut memory, used, df);
                memory.push_str(" / ");
            }
            crate::format::size_append_num(&mut memory, total, df);
        }
        if let Some(used) = gpu.dedicated_used {
            let used_percent = used as f64 / total as f64 * 100.0;
            if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                if !memory.is_empty() {
                    memory.push_str(", ");
                }
                crate::format::percent_append_num(&mut memory, used_percent, percent, false, ctx, df);
            }
            if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                if !memory.is_empty() {
                    memory.push(' ');
                }
                crate::format::percent_append_bar(&mut memory, used_percent, percent, ctx, df);
            }
        }
        if !memory.is_empty() {
            value.push_str(" (");
            value.push_str(&memory);
            value.push(')');
        }
    }
    match gpu.gpu_type {
        GPU_TYPE_INTEGRATED => value.push_str(" [Integrated]"),
        GPU_TYPE_DISCRETE => value.push_str(" [Discrete]"),
        _ => {},
    }
    value
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let options = GpuOptions::from_instance(instance);
    let percent = super::percent_config(
        instance.entry,
        crate::format::PercentModuleConfig { green: 50, yellow: 80, type_flags: 0 },
    );
    let ctx = super::print_ctx(instance);
    let Ok(gpus) = detect(&options) else {
        return Vec::new();
    };
    // ffPrintGPU indexes the key when more than one GPU prints.
    gpus.iter()
        .enumerate()
        .map(|(position, gpu)| {
            let index = if gpus.len() == 1 { 0 } else { position + 1 };
            let key = if index == 0 {
                "GPU".to_string()
            } else {
                format!("{} {index}", instance.display_name("gpu"))
            };
            let value = if let Some(format) = crate::modules::entry_format(instance.entry) {
                let df = &instance.display_format;
                let percent_type_flags = if percent.type_flags == 0 { df.percent_type } else { percent.type_flags };
                let mut temp_str = String::new();
                if let Some(temperature) = gpu.temperature {
                    crate::format::temps_append_num(
                        &mut temp_str,
                        temperature,
                        crate::format::ColorRangeConfig {
                            green: options.temp_range.green,
                            yellow: options.temp_range.yellow,
                        },
                        &ctx,
                        df,
                    );
                }
                let mut d_total = String::new();
                let mut d_used = String::new();
                let mut d_percent_num = String::new();
                let mut d_percent_bar = String::new();
                if let Some(total) = gpu.dedicated_total {
                    crate::format::size_append_num(&mut d_total, total, df);
                }
                if let Some(used) = gpu.dedicated_used {
                    crate::format::size_append_num(&mut d_used, used, df);
                }
                if let (Some(total), Some(used)) = (gpu.dedicated_total, gpu.dedicated_used) {
                    let percentage = used as f64 / total as f64 * 100.0;
                    if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                        crate::format::percent_append_num(&mut d_percent_num, percentage, percent, false, &ctx, df);
                    }
                    if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                        crate::format::percent_append_bar(&mut d_percent_bar, percentage, percent, &ctx, df);
                    }
                }
                let mut s_total = String::new();
                let mut s_used = String::new();
                let mut s_percent_num = String::new();
                let mut s_percent_bar = String::new();
                if let Some(total) = gpu.shared_total {
                    crate::format::size_append_num(&mut s_total, total, df);
                }
                if let Some(used) = gpu.shared_used {
                    crate::format::size_append_num(&mut s_used, used, df);
                }
                if let (Some(total), Some(used)) = (gpu.shared_total, gpu.shared_used) {
                    let percentage = used as f64 / total as f64 * 100.0;
                    if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                        crate::format::percent_append_num(&mut s_percent_num, percentage, percent, false, &ctx, df);
                    }
                    if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                        crate::format::percent_append_bar(&mut s_percent_bar, percentage, percent, &ctx, df);
                    }
                }
                let mut frequency = String::new();
                crate::format::freq_append_num(&mut frequency, gpu.frequency, df);
                let mut core_usage_num = String::new();
                let mut core_usage_bar = String::new();
                if let Some(usage) = gpu.core_usage {
                    if percent_type_flags & crate::format::percent_type::NUM_BIT != 0 {
                        crate::format::percent_append_num(&mut core_usage_num, usage, percent, false, &ctx, df);
                    }
                    if percent_type_flags & crate::format::percent_type::BAR_BIT != 0 {
                        crate::format::percent_append_bar(&mut core_usage_bar, usage, percent, &ctx, df);
                    }
                }
                let (max_speed, curr_speed) = if gpu.pcie_max == (0, 0) {
                    (String::new(), String::new())
                } else {
                    (
                        format!("{} x{}", gpu.pcie_max.0, gpu.pcie_max.1),
                        format!("{} x{}", gpu.pcie_curr.0, gpu.pcie_curr.1),
                    )
                };
                let type_name = match gpu.gpu_type {
                    GPU_TYPE_INTEGRATED => "Integrated",
                    GPU_TYPE_DISCRETE => "Discrete",
                    _ => "Unknown",
                };
                let core_count = gpu.core_count.unwrap_or(-1);
                let args = [
                    crate::format_args::FormatArg { name: "vendor", value: crate::format_args::ArgValue::Str(&gpu.vendor) },
                    crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&gpu.name) },
                    crate::format_args::FormatArg { name: "driver", value: crate::format_args::ArgValue::Str(&gpu.driver) },
                    crate::format_args::FormatArg { name: "temperature", value: crate::format_args::ArgValue::Str(&temp_str) },
                    crate::format_args::FormatArg { name: "core-count", value: crate::format_args::ArgValue::Int(core_count) },
                    crate::format_args::FormatArg { name: "type", value: crate::format_args::ArgValue::Str(type_name) },
                    crate::format_args::FormatArg { name: "dedicated-total", value: crate::format_args::ArgValue::Str(&d_total) },
                    crate::format_args::FormatArg { name: "dedicated-used", value: crate::format_args::ArgValue::Str(&d_used) },
                    crate::format_args::FormatArg { name: "shared-total", value: crate::format_args::ArgValue::Str(&s_total) },
                    crate::format_args::FormatArg { name: "shared-used", value: crate::format_args::ArgValue::Str(&s_used) },
                    crate::format_args::FormatArg { name: "platform-api", value: crate::format_args::ArgValue::Str(&gpu.platform_api) },
                    crate::format_args::FormatArg { name: "frequency", value: crate::format_args::ArgValue::Str(&frequency) },
                    crate::format_args::FormatArg { name: "index", value: crate::format_args::ArgValue::UInt(index as u32) },
                    crate::format_args::FormatArg { name: "dedicated-percentage-num", value: crate::format_args::ArgValue::Str(&d_percent_num) },
                    crate::format_args::FormatArg { name: "dedicated-percentage-bar", value: crate::format_args::ArgValue::Str(&d_percent_bar) },
                    crate::format_args::FormatArg { name: "shared-percentage-num", value: crate::format_args::ArgValue::Str(&s_percent_num) },
                    crate::format_args::FormatArg { name: "shared-percentage-bar", value: crate::format_args::ArgValue::Str(&s_percent_bar) },
                    crate::format_args::FormatArg { name: "core-usage-num", value: crate::format_args::ArgValue::Str(&core_usage_num) },
                    crate::format_args::FormatArg { name: "core-usage-bar", value: crate::format_args::ArgValue::Str(&core_usage_bar) },
                    crate::format_args::FormatArg { name: "memory-type", value: crate::format_args::ArgValue::Str(&gpu.memory_type) },
                    crate::format_args::FormatArg { name: "pcie-max-speed", value: crate::format_args::ArgValue::Str(&max_speed) },
                    crate::format_args::FormatArg { name: "pcie-curr-speed", value: crate::format_args::ArgValue::Str(&curr_speed) },
                ];
                crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                )
            } else {
                item_value(gpu, options.temp_range, percent, &ctx, &instance.display_format)
            };
            Row::new(&key, value).with_index(index as u32)
        })
        .collect()
}

/// ffGenerateGPUJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    match detect(&GpuOptions::from_instance(instance)) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(gpus) => {
            let mut arr = Json::Array(Vec::new());
            for gpu in &gpus {
                let mut obj = Json::obj();
                match gpu.index {
                    Some(index) => obj.push("index", index as u64),
                    None => obj.push("index", Json::Null),
                }
                match gpu.core_count {
                    Some(count) => obj.push("coreCount", count as i64),
                    None => obj.push("coreCount", Json::Null),
                }
                match gpu.core_usage {
                    Some(usage) => obj.push("coreUsage", usage),
                    None => obj.push("coreUsage", Json::Null),
                }

                let mut memory = Json::obj();
                let mut dedicated = Json::obj();
                match gpu.dedicated_total {
                    Some(total) => dedicated.push("total", total),
                    None => dedicated.push("total", Json::Null),
                }
                match gpu.dedicated_used {
                    Some(used) => dedicated.push("used", used),
                    None => dedicated.push("used", Json::Null),
                }
                memory.push("dedicated", dedicated);
                let mut shared = Json::obj();
                match gpu.shared_total {
                    Some(total) => shared.push("total", total),
                    None => shared.push("total", Json::Null),
                }
                match gpu.shared_used {
                    Some(used) => shared.push("used", used),
                    None => shared.push("used", Json::Null),
                }
                memory.push("shared", shared);
                if gpu.memory_type.is_empty() {
                    memory.push("type", Json::Null);
                } else {
                    memory.push("type", gpu.memory_type.clone());
                }
                obj.push("memory", memory);

                obj.push("driver", gpu.driver.clone());
                obj.push("name", gpu.name.clone());
                match gpu.temperature {
                    Some(temperature) => obj.push("temperature", temperature),
                    None => obj.push("temperature", Json::Null),
                }
                match gpu.gpu_type {
                    GPU_TYPE_INTEGRATED => obj.push("type", "Integrated"),
                    GPU_TYPE_DISCRETE => obj.push("type", "Discrete"),
                    _ => obj.push("type", Json::Null),
                }
                obj.push("vendor", gpu.vendor.clone());
                obj.push("platformApi", gpu.platform_api.clone());
                if gpu.frequency != 0 {
                    obj.push("frequency", gpu.frequency as u64);
                } else {
                    obj.push("frequency", Json::Null);
                }
                obj.push("deviceId", gpu.device_id);
                if gpu.pcie_max == (0, 0) && gpu.pcie_curr == (0, 0) {
                    obj.push("pcieSpeed", Json::Null);
                } else {
                    let mut pcie = Json::obj();
                    let mut max = Json::obj();
                    max.push("gen", gpu.pcie_max.0 as u64);
                    max.push("lanes", gpu.pcie_max.1 as u64);
                    pcie.push("max", max);
                    let mut current = Json::obj();
                    current.push("gen", gpu.pcie_curr.0 as u64);
                    current.push("lanes", gpu.pcie_curr.1 as u64);
                    pcie.push("current", current);
                    obj.push("pcieSpeed", pcie);
                }
                arr.push_value(obj);
            }
            JsonOutcome::Result(arr)
        },
    }
}

/// The dedicated/shared memory object the opencl and vulkan nested GPU
/// objects carry (unset sizes are null).
fn gpu_memory_json(gpu: &GpuResult) -> Json {
    let mut memory = Json::obj();
    let mut dedicated = Json::obj();
    match gpu.dedicated_total {
        Some(total) => dedicated.push("total", total),
        None => dedicated.push("total", Json::Null),
    }
    match gpu.dedicated_used {
        Some(used) => dedicated.push("used", used),
        None => dedicated.push("used", Json::Null),
    }
    memory.push("dedicated", dedicated);
    let mut shared = Json::obj();
    match gpu.shared_total {
        Some(total) => shared.push("total", total),
        None => shared.push("total", Json::Null),
    }
    match gpu.shared_used {
        Some(used) => shared.push("used", used),
        None => shared.push("used", Json::Null),
    }
    memory.push("shared", shared);
    memory
}

/// The GPU object inside the opencl JSON result: type/vendor/name/driver/
/// platformApi/coreCount/frequency/memory/deviceId. Unlike the GPU module's
/// result, an unknown type prints as "Unknown".
pub(crate) fn gpu_opencl_json(gpu: &GpuResult) -> Json {
    let mut obj = Json::obj();
    match gpu.gpu_type {
        GPU_TYPE_INTEGRATED => obj.push("type", "Integrated"),
        GPU_TYPE_DISCRETE => obj.push("type", "Discrete"),
        _ => obj.push("type", "Unknown"),
    }
    obj.push("vendor", gpu.vendor.clone());
    obj.push("name", gpu.name.clone());
    obj.push("driver", gpu.driver.clone());
    obj.push("platformApi", gpu.platform_api.clone());
    match gpu.core_count {
        Some(count) => obj.push("coreCount", count as i64),
        None => obj.push("coreCount", Json::Null),
    }
    obj.push("frequency", gpu.frequency as u64);
    obj.push("memory", gpu_memory_json(gpu));
    obj.push("deviceId", gpu.device_id);
    obj
}

/// The GPU object inside the vulkan JSON result: deviceId sits before the
/// memory and the compute fields are absent.
pub(crate) fn gpu_vulkan_json(gpu: &GpuResult) -> Json {
    let mut obj = Json::obj();
    match gpu.gpu_type {
        GPU_TYPE_INTEGRATED => obj.push("type", "Integrated"),
        GPU_TYPE_DISCRETE => obj.push("type", "Discrete"),
        _ => obj.push("type", "Unknown"),
    }
    obj.push("vendor", gpu.vendor.clone());
    obj.push("name", gpu.name.clone());
    obj.push("driver", gpu.driver.clone());
    obj.push("platformApi", gpu.platform_api.clone());
    obj.push("deviceId", gpu.device_id);
    obj.push("memory", gpu_memory_json(gpu));
    obj
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pci_addr_to_id_matches_ffgpu() {
        // 0000:01:00.0, the reference machine's GPU address.
        assert_eq!(pci_addr_to_id(0, 1, 0, 0), 256);
        // Intel's reserved integrated graphics address.
        assert_eq!(pci_addr_to_id(0, 0, 2, 0), 16);
    }

    #[test]
    fn vendor_strings_match_ffgpugetvendorstring() {
        assert_eq!(vendor_string(0x10de), Some("NVIDIA"));
        assert_eq!(vendor_string(0x1002), Some("AMD"));
        assert_eq!(vendor_string(0x8086), Some("Intel"));
        assert_eq!(vendor_string(0x1234), Some("QEMU"));
        assert_eq!(vendor_string(0x9999), None);
    }

    #[test]
    fn parse_model_name_matches_upstream_272() {
        // hwdb bracket form reduces to the marketing name.
        assert_eq!(
            parse_model_name("E:ID_MODEL_FROM_DATABASE=GA106 [GeForce RTX 3050 OEM]\n", "E:ID_MODEL_FROM_DATABASE=", false).as_deref(),
            Some("GeForce RTX 3050 OEM")
        );
        // NVIDIA driver Model line: the repeated vendor prefix is dropped.
        assert_eq!(
            parse_model_name("Model: \t\t NVIDIA GeForce RTX 3050 OEM\nIRQ: 162\n", "Model:", true).as_deref(),
            Some("GeForce RTX 3050 OEM")
        );
        // ...but only when asked, and case-insensitively.
        assert_eq!(
            parse_model_name("Model: nvidia GeForce\n", "Model:", true).as_deref(),
            Some("GeForce")
        );
        assert_eq!(
            parse_model_name("Model: NVIDIA GeForce\n", "Model:", false).as_deref(),
            Some("NVIDIA GeForce")
        );
        // Hex escapes decode before trimming/brackets.
        assert_eq!(
            parse_model_name("E:ID_MODEL_FROM_DATABASE=Foo \\x5bBar\\x5d\n", "E:ID_MODEL_FROM_DATABASE=", false).as_deref(),
            Some("Bar")
        );
        // No matching line, an empty value and a name that brackets away
        // to nothing all fail so the caller falls back to pci.ids.
        assert_eq!(parse_model_name("Other: x\n", "Model:", true), None);
        assert_eq!(parse_model_name("Model:\n", "Model:", true), None);
        assert_eq!(parse_model_name("Model: []\n", "Model:", false), None);
        // RedHat (Virtio GPU) is integrated like VMware/Parallels.
        let mut gpu = GpuResult { vendor: "RedHat".to_string(), ..GpuResult::default() };
        detect_type_by_vendor_and_name(&mut gpu);
        assert_eq!(gpu.gpu_type, GPU_TYPE_INTEGRATED);
    }

    // pci.ids is not shipped on Android/Termux, so fill_vendor_and_name
    // cannot resolve device names there; skip when no pci.ids is installed.
    #[test]
    #[cfg(not(target_os = "android"))]
    fn modalias_and_names_resolve_like_ffgpu() {
        if !PCI_IDS_PATHS.iter().any(|path| std::path::Path::new(path).is_file()) {
            return;
        }
        // The vendor is set from ffGPUGetVendorString before the lookup.
        let mut gpu = GpuResult { vendor: "NVIDIA".to_string(), ..GpuResult::default() };
        fill_vendor_and_name(&mut gpu, 0, 0x10de, 0x2508);
        assert_eq!(gpu.vendor, "NVIDIA");
        assert_eq!(gpu.name, "GeForce RTX 3050 OEM");

        // A synthesized name when pci.ids has no entry.
        let mut gpu = GpuResult { vendor: "NVIDIA".to_string(), ..GpuResult::default() };
        fill_vendor_and_name(&mut gpu, 0, 0x10de, 0xffff);
        assert_eq!(gpu.name, "NVIDIA Device FFFF (VGA compatible)");
    }
}
