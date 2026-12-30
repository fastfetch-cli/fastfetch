//! `cpu` module: full CPU detection, ported from detection/cpu/cpu.c,
//! cpu_linux.c (x86 path) and cpu_x86.c. The JSON result exposes all
//! fields; the text value is "name (cores) @ X GHz".

use crate::{
    cpu_x86,
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

#[derive(Default)]
pub struct CpuResult {
    pub name: String,
    pub vendor: String,
    pub packages: u16,
    pub cores_physical: u16,
    pub cores_logical: u16,
    pub cores_online: u16,
    pub numa_nodes: u16,
    pub frequency_base: u32,
    pub frequency_max: u32,
    /// (count, freq MHz) pairs, like the upstream 16-entry array.
    pub core_types: Vec<(u32, u32)>,
    /// The --temp option isn't exposed by this CLI (upstream defaults it
    /// off), so the temperature is always unset.
    pub temperature: Option<f64>,
    pub march: Option<&'static str>,
    pub code_name: Option<&'static str>,
    pub technology: Option<&'static str>,
}



/// Count the CPUs in a sysfs range list like "0-3,8-11".
fn count_cpu_list(path: &str) -> Option<u16> {
    let content = util::read_file(path)?;
    let mut count = 0u16;
    for range in content.trim().split(',') {
        let range = range.trim();
        match range.split_once('-') {
            Some((low, high)) => {
                let (low, high) = (low.trim().parse::<u32>().ok()?, high.trim().parse::<u32>().ok()?);
                count += (high - low + 1) as u16;
            },
            None => count += range.parse::<u32>().ok()?.min(1) as u16,
        }
    }
    Some(count)
}

/// get_nprocs_conf / get_nprocs via the sysfs cpu lists, falling back to
/// the cpuinfo processor lines.
fn processor_counts() -> (u16, u16) {
    let fallback = || -> u16 {
        util::read_file("/proc/cpuinfo")
            .map(|content| {
                content
                    .lines()
                    .filter(|line| {
                        util::parse_colon_line(line).is_some_and(|(key, _)| key == "processor")
                    })
                    .count() as u16
            })
            .unwrap_or(0)
    };
    (
        count_cpu_list("/sys/devices/system/cpu/present").unwrap_or_else(fallback),
        count_cpu_list("/sys/devices/system/cpu/online").unwrap_or_else(fallback),
    )
}

/// getPackageCount: the number of distinct "physical id" values.
fn package_count(cpuinfo: &str) -> u16 {
    let mut ids = std::collections::HashSet::new();
    for line in cpuinfo.lines() {
        if let Some((key, value)) = util::parse_colon_line(line)
            && key == "physical id"
            && let Ok(id) = value.trim().parse::<u32>()
        {
            ids.insert(id);
        }
    }
    ids.len() as u16
}

/// parseCpuInfo (x86 branch): name, vendor, "cpu cores", "cpu MHz" from
/// the first processor block, stopping at its trailing blank line.
fn parse_cpu_info(
    cpuinfo: &str,
) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    let mut name = None;
    let mut vendor = None;
    let mut cores = None;
    let mut mhz = None;
    for line in cpuinfo.lines() {
        if line.is_empty() && name.is_some() {
            break;
        }
        if let Some((key, value)) = util::parse_colon_line(line) {
            match key {
                "model name" | "Hardware" | "cpu model" | "Model Name" | "CPU" | "cpu"
                    if name.is_none() =>
                {
                    name = Some(value.to_string());
                },
                "vendor_id" if vendor.is_none() => vendor = Some(value.to_string()),
                "cpu cores" if cores.is_none() => cores = Some(value.to_string()),
                "cpu MHz" | "clock" | "Clocking" | "CPU MHz" if mhz.is_none() => {
                    mhz = Some(value.to_string());
                },
                _ => {},
            }
        }
    }
    (name, vendor, cores, mhz)
}

/// getFrequency: kHz sysfs value → MHz, cpuinfo_ preferred over scaling_.
fn get_frequency(policy: &std::path::Path, cpuinfo_file: &str, scaling_file: Option<&str>) -> u32 {
    if let Some(value) = util::read_trimmed_in(policy, cpuinfo_file)
        && let Ok(khz) = value.trim().parse::<u32>()
    {
        return khz / 1000;
    }
    if let Some(scaling_file) = scaling_file
        && let Some(value) = util::read_trimmed_in(policy, scaling_file)
        && let Ok(khz) = value.trim().parse::<u32>()
    {
        return khz / 1000;
    }
    0
}

/// detectFrequency: the cpufreq policies with their max/base frequencies
/// and, with showPeCoreCount on (the default), the per-frequency core
/// counts from affected_cpus.
fn detect_frequency(cpu: &mut CpuResult) -> bool {
    let Ok(dir) = std::fs::read_dir("/sys/devices/system/cpu/cpufreq/") else {
        return false;
    };
    for entry in dir.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("policy")
            || !name["policy".len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        {
            continue;
        }
        let policy = entry.path();

        let fmax = get_frequency(&policy, "cpuinfo_max_freq", Some("scaling_max_freq"));
        if fmax == 0 {
            continue;
        }

        // With showPeCoreCount on, every policy contributes its core count
        // even when its max frequency is not the new maximum.
        if cpu.frequency_max < fmax {
            cpu.frequency_max = fmax;
        }

        let fbase = get_frequency(&policy, "base_frequency", None);
        if fbase > 0 {
            cpu.frequency_base = cpu.frequency_base.max(fbase);
        }

        let freq = if fbase == 0 { fmax } else { fbase };
        let index = match cpu.core_types.iter().position(|&(_, f)| f == freq) {
            Some(index) => index,
            None => {
                cpu.core_types.push((0, freq));
                cpu.core_types.len() - 1
            },
        };
        if let Some(affected) = util::read_trimmed_in(&policy, "affected_cpus") {
            cpu.core_types[index].0 +=
                affected.split(' ').filter(|s| !s.is_empty()).count() as u32;
        }
    }
    true
}

/// detectNumaNodes: the nodeN directories under /sys/devices/system/node.
fn detect_numa_nodes(cpu: &mut CpuResult) {
    let Ok(dir) = std::fs::read_dir("/sys/devices/system/node/") else {
        return;
    };
    for entry in dir.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("node")
            && name["node".len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        {
            cpu.numa_nodes += 1;
        }
    }
}

/// ffCPUAppleCodeToName: Apple SoC code (the digits of the DeviceTree
/// `apple,t<code>` compatible) to its marketing name.
pub(crate) fn apple_code_to_name(code: u32) -> Option<&'static str> {
    Some(match code {
        8960 => "Apple A7",
        7000 => "Apple A8",
        7001 => "Apple A8X",
        8000 | 8003 => "Apple A9",
        8001 => "Apple A9X",
        8010 => "Apple A10 Fusion",
        8011 => "Apple A10X Fusion",
        8015 => "Apple A11 Bionic",
        8020 => "Apple A12 Bionic",
        8027 => "Apple A12X / A12Z Bionic",
        8030 => "Apple A13 Bionic",
        8101 => "Apple A14 Bionic",
        8103 => "Apple M1",
        6000 => "Apple M1 Pro",
        6001 => "Apple M1 Max",
        6002 => "Apple M1 Ultra",
        8110 => "Apple A15 Bionic",
        8112 => "Apple M2",
        6020 => "Apple M2 Pro",
        6021 => "Apple M2 Max",
        6022 => "Apple M2 Ultra",
        8120 => "Apple A16 Bionic",
        8130 => "Apple A17 Pro",
        8122 => "Apple M3",
        6030 => "Apple M3 Pro",
        6031 | 6034 => "Apple M3 Max",
        8132 => "Apple M4",
        6040 => "Apple M4 Pro",
        6041 => "Apple M4 Max",
        8140 => "Apple A18 Pro",
        8150 => "Apple A19 / A19 Pro",
        8142 => "Apple M5",
        6050 => "Apple M5 Pro / Max",
        8152 => "Apple M6",
        _ => return None,
    })
}

/// ffCPUQualcommSnapdragonToName's /sys/devices/soc0/soc_id lookup:
/// Qualcomm's ID table maps SoC IDs to marketing names.
fn qualcomm_soc_id_name() -> Option<String> {
    use std::io::Read;
    let mut content = [0u8; 16];
    let mut file = std::fs::File::open("/sys/devices/soc0/soc_id").ok()?;
    let length = file.read(&mut content).ok()?;
    if length < 1 || content[length - 1] != b'\n' {
        return None;
    }
    let text = std::str::from_utf8(&content[..length]).ok()?;
    let digits: String = text.trim_start().chars().take_while(char::is_ascii_digit).collect();
    let soc_id = digits.parse::<u64>().unwrap_or(u64::MAX);
    let soc = match soc_id {
        // glymur
        662 => "X2 Elite Extreme X2E-94/96-100",
        698 => "X2 Elite X2E-88/90-100",
        // mahua
        699 => "X2 Elite X2E-80/84-100",
        693 => "X2 Elite X2E-78-100",
        728 => "X2 Plus X2P-64-100",
        // kalambo
        719 => "X2 Plus X2P-42-100",
        // hamoa
        555 => "X Elite X1E-78/80/84-100",
        615 => "X Plus X1P-64/66-100",
        616 => "X X1-26-101",
        // purwa
        635 => "X X1-26-100 / X Plus X1P-42/46-100",
        // sm8950
        735 => "8 Elite Gen 6",
        // sm8975
        707 => "8 Elite Extreme Gen 6",
        // sm8850
        660 => "8 Elite Gen 5",
        // sm8750
        618 => "8 Elite",
        // sm8650
        557 => "8 Gen 3",
        // sm8550
        519 => "8 Gen 2",
        // sm8475
        530 | 531 | 540 => "8+ Gen 1",
        // sm8450
        457 | 482 => "8 Gen 1",
        // sm7750
        659 => "7 Gen 4",
        // sm7635
        636 => "7s Gen 3",
        // sm7450
        506 | 547 => "7 Gen 1",
        // sm6650
        640 | 641 => "6 Gen 4",
        // sm6375
        507 => "6s Gen 3",
        // sm6115
        444 => "6s 4G Gen 1",
        // sm4450
        568 => "4 Gen 2",
        _ => return None,
    };
    Some(format!("Qualcomm Snapdragon {soc}"))
}

/// detectSocName: the DeviceTree compatible list fallback for boards whose
/// /proc/cpuinfo carries no model name. OpenWrt ramips uses chip IDs like
/// "mediatek,mt7621-soc"; skipping that suffix would select the board name.
fn detect_soc_name() -> Option<(String, String)> {
    use std::io::Read;
    let mut content = [0u8; 512];
    let mut file = std::fs::File::open("/sys/firmware/devicetree/base/compatible").ok()?;
    let mut length = 0usize;
    while length < content.len() {
        let n = file.read(&mut content[length..]).ok()?;
        if n == 0 {
            break;
        }
        length += n;
    }
    if length < 4 || content[length - 1] != 0 {
        return None;
    }
    let data = &content[..length - 1];
    let mut entries: Vec<&[u8]> = data.split(|b| *b == 0).collect();
    // The kernel lists most-specific first; upstream walks from the end.
    while let Some(part) = entries.pop() {
        if part.len() < 3 {
            continue;
        }
        let Some(comma) = part.iter().position(|b| *b == b',') else {
            continue;
        };
        let vendor = &part[..comma];
        let model = &part[comma + 1..];
        if vendor.is_empty() || model.is_empty() {
            continue;
        }
        if model.ends_with(b"-platform") {
            continue;
        }
        if model.ends_with(b"-soc") {
            let mediatek = part.starts_with(b"mediatek,mt");
            let ralink = part.starts_with(b"ralink,mt") || part.starts_with(b"ralink,rt");
            if model.len() > 2
                && model[2].is_ascii_digit()
                && (mediatek || ralink)
            {
                let vendor_name = if mediatek { "MediaTek" } else { "Ralink" };
                let model_name = String::from_utf8_lossy(&model[..model.len() - "-soc".len()]).to_uppercase();
                return Some((model_name, vendor_name.to_string()));
            }
            continue;
        }
        let vendor = String::from_utf8_lossy(vendor).into_owned();
        let model = String::from_utf8_lossy(model).into_owned();
        return Some(match vendor.as_str() {
            "apple" => {
                let name = if let Some(code) = model.strip_prefix('t').and_then(|digits| digits.parse::<u32>().ok()) {
                    apple_code_to_name(code).map(str::to_string).unwrap_or_else(|| format!("Apple Silicon {model}"))
                } else {
                    model.clone()
                };
                (name, "Apple".to_string())
            },
            "qcom" => {
                let name = if data.windows("x1e001de".len()).any(|window| window == b"x1e001de") {
                    "Qualcomm Snapdragon X Elite X1E-00-1DE".to_string()
                } else if let Some(name) = qualcomm_soc_id_name() {
                    name
                } else if let Some(code) = model.strip_prefix("sc").and_then(|digits| digits.parse::<u32>().ok()) {
                    match code {
                        7180 => "Qualcomm Snapdragon 7c".to_string(),
                        7280 => "Qualcomm Snapdragon 7c+ Gen 3".to_string(),
                        8180 => "Qualcomm Snapdragon 8cx Gen 2 5G".to_string(),
                        8280 => "Qualcomm Snapdragon 8cx Gen 3".to_string(),
                        _ => format!("Qualcomm Snapdragon SC{code}"),
                    }
                } else {
                    model.clone()
                };
                (name, "Qualcomm".to_string())
            },
            "brcm" => (model.to_uppercase(), "Broadcom".to_string()),
            "thead" => (model.to_uppercase(), "T-Head".to_string()),
            other => {
                let mut chars = other.chars();
                let capitalized = match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                };
                (model, capitalized)
            },
        });
    }
    None
}

/// detectCPUX86 + ffDetectCPUImpl.
pub fn detect() -> Result<CpuResult, &'static str> {
    let mut cpu = CpuResult::default();

    // The temperature stays unset: --temp is not exposed by this CLI.

    let Some(cpuinfo) = util::read_file("/proc/cpuinfo").filter(|content| !content.is_empty())
    else {
        return Err("ffReadFileBuffer(\"/proc/cpuinfo\") failed");
    };

    let soc = detect_soc_name();
    let (name, vendor, cores, mhz) = parse_cpu_info(&cpuinfo);
    cpu.name = soc.as_ref().map(|(name, _)| name.clone()).or(name).unwrap_or_default();
    cpu.vendor = soc.as_ref().map(|(_, vendor)| vendor.clone()).or(vendor).unwrap_or_default();

    (cpu.cores_logical, cpu.cores_online) = processor_counts();
    cpu.packages = package_count(&cpuinfo);
    cpu.cores_physical = cores
        .and_then(|cores| cores.trim().parse::<u16>().ok())
        .unwrap_or(0);
    if cpu.cores_physical > 0 && cpu.packages > 1 {
        cpu.cores_physical *= cpu.packages;
    }

    // Ref https://github.com/fastfetch-cli/fastfetch/issues/1194
    cpu_x86::detect_by_cpuid(&mut cpu);
    if !detect_frequency(&mut cpu) || cpu.frequency_base == 0 {
        // /proc/cpuinfo's "cpu MHz" is commonly decimal ("1496.334");
        // upstream ffStrbufToUInt parses only its leading integer part.
        cpu.frequency_base = mhz
            .as_deref()
            .and_then(|mhz| {
                let digits = mhz.trim_start().split(|c: char| !c.is_ascii_digit()).next().unwrap_or("");
                digits.parse::<u32>().ok()
            })
            .unwrap_or(0);
    }

    detect_numa_nodes(&mut cpu);

    // ffDetectCPU's name cleanup.
    for remove in [
        " CPU", " FPU", " APU", " Processor", " Dual-Core", " Quad-Core", " Six-Core",
        " Eight-Core", " Ten-Core", " 2-Core", " 4-Core", " 6-Core", " 8-Core", " 10-Core",
        " 12-Core", " 14-Core", " 16-Core",
    ] {
        while let Some(index) = cpu.name.find(remove) {
            cpu.name.replace_range(index..index + remove.len(), "");
        }
    }
    for marker in [" w/ Radeon ", " with Radeon "] {
        if let Some(index) = cpu.name.find(marker) {
            cpu.name.truncate(index);
        }
    }
    if let Some(index) = cpu.name.find('@') {
        cpu.name.truncate(index);
    }
    cpu.name = cpu.name.trim_end().to_string();
    while cpu.name.contains("  ") {
        cpu.name = cpu.name.replace("  ", " ");
    }

    cpu_x86::detect_x86_specific(&mut cpu);

    // Android /proc/cpuinfo rarely carries a model name; upstream fills the
    // gaps from SoC system properties (cpu_linux.c detectAndroid).
    #[cfg(target_os = "android")]
    detect_android(&mut cpu);

    Ok(cpu)
}

/// Vendor spelling cleanup from detectAndroid: QTI becomes Qualcomm, any
/// casing of MediaTek becomes MediaTek, anything else gets an uppercased
/// first letter.
#[allow(dead_code)]
fn normalise_android_vendor(vendor: &str) -> String {
    if vendor == "QTI" {
        return "Qualcomm".to_string();
    }
    if vendor.eq_ignore_ascii_case("mediatek") {
        return "MediaTek".to_string();
    }
    let mut chars = vendor.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// detectAndroid, minus the Qualcomm/MediaTek/Exynos marketing-name tables
/// (raw SoC codes like `SM8750` therefore stay as-is on Android).
#[cfg(target_os = "android")]
fn detect_android(cpu: &mut CpuResult) {
    if cpu.name.is_empty()
        && let Some(model) = util::android_property("ro.soc.model")
    {
        cpu.name = model;
        cpu.vendor.clear();
    }
    if cpu.vendor.is_empty() {
        cpu.vendor = [
            "ro.soc.manufacturer",
            "ro.product.product.manufacturer",
            "ro.product.vendor.manufacturer",
        ]
        .iter()
        .find_map(|prop| util::android_property(prop))
        .unwrap_or_default();
        if cpu.vendor.is_empty()
            && cpu.name.is_empty()
            && let Some(platform) = util::android_property("ro.mediatek.platform")
        {
            cpu.name = platform;
            cpu.vendor = "MediaTek".to_string();
        }
    }
    cpu.vendor = normalise_android_vendor(&cpu.vendor);
}

/// Module options, ported from ffInitCPUOptions/ffParseCPUJsonObject: temp
/// off, showPeCoreCount on, tempConfig {60, 80}.
#[derive(Default)]
pub(crate) struct CpuOptions {
    temp: bool,
    show_pe_core_count: bool,
    temp_sensor: Option<String>,
    temp_range: super::TempRange,
}

impl CpuOptions {
    fn from_instance(instance: &Instance) -> Self {
        let mut options = Self { show_pe_core_count: true, ..Self::default() };
        let Some(entry) = instance.entry else {
            return options;
        };
        if let Some(value) = entry.get("temp") {
            options.temp = super::parse_temp(value, &mut options.temp_range);
        }
        options.show_pe_core_count = entry
            .get("showPeCoreCount")
            .and_then(crate::jsonc::Value::as_bool)
            .unwrap_or(true);
        options.temp_sensor = entry
            .get("tempSensor")
            .and_then(crate::jsonc::Value::as_str)
            .map(str::to_string);
        options
    }
}

/// readTempFile: millidegree Celsius value; reject NaN, infinities and
/// implausible readings (-100..200 °C).
fn read_temp_file(path: &std::path::Path) -> Option<f64> {
    let content = std::fs::read_to_string(path).ok()?;
    let value = content.trim().parse::<f64>().ok()?;
    if !(-100000.0..=200000.0).contains(&value) {
        return None;
    }
    Some(value / 1000.)
}

/// parseTZDir: thermal_zone type starting with cpu/soc (or x86_pkg_temp on
/// x86) reading "temp".
fn parse_tz_dir(dir: &std::path::Path) -> Option<f64> {
    let kind = std::fs::read_to_string(dir.join("type")).ok()?;
    let kind = kind.trim_end();
    if !kind.starts_with("cpu")
        && !kind.starts_with("soc")
        && kind != "x86_pkg_temp"
    {
        return None;
    }
    read_temp_file(&dir.join("temp"))
}

/// parseHwmonDir: hwmon name containing "cpu", or k10temp/fam15h_power
/// (AMD)/coretemp (Intel), reading "temp1_input" and falling back to any
/// other tempN_input channel when it is absent or invalid.
fn parse_hwmon_dir(dir: &std::path::Path) -> Option<f64> {
    let name = std::fs::read_to_string(dir.join("name")).ok()?;
    let name = name.trim_end();
    if !name.contains("cpu")
        && name != "k10temp"
        && name != "fam15h_power"
        && name != "coretemp"
    {
        return None;
    }
    if let Some(result) = read_temp_file(&dir.join("temp1_input")) {
        return Some(result);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let file_name = file_name.to_string_lossy();
        let Some(rest) = file_name.strip_prefix("temp") else {
            continue;
        };
        if !rest.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            continue;
        }
        let suffix = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        if suffix != "_input" {
            continue;
        }
        if let Some(result) = read_temp_file(&entry.path()) {
            return Some(result);
        }
    }
    None
}

/// detectCPUTemp: an explicit tempSensor (hwmonN / thermal_zoneN /
/// cputemp.N / absolute path; directory read of temp1_input or temp, file
/// read otherwise), else the hwmon scan, else the thermal-zone scan.
fn detect_cpu_temp(options: &CpuOptions, vendor: &str) -> Option<f64> {
    let _ = vendor;
    if let Some(sensor) = &options.temp_sensor {
        let scan = |base: &str, file: &str| -> Option<f64> {
            let dir = std::path::Path::new(base).join(sensor);
            if dir.is_dir() {
                read_temp_file(&dir.join(file))
            } else {
                read_temp_file(&std::path::Path::new(base).join(sensor))
            }
        };
        let digits_after = |prefix: &str| sensor[prefix.len()..].chars().next().is_some_and(|c| c.is_ascii_digit());
        return if sensor.starts_with("hwmon") && digits_after("hwmon") {
            scan("/sys/class/hwmon/", "temp1_input")
        } else if sensor.starts_with("thermal_zone") && digits_after("thermal_zone") {
            scan("/sys/class/thermal/", "temp")
        } else if sensor.starts_with("cputemp.") && digits_after("cputemp.") {
            scan("/sys/devices/platform/", "temp1_input")
        } else if sensor.starts_with('/') {
            let path = std::path::Path::new(sensor);
            if path.is_dir() {
                read_temp_file(&path.join("temp1_input"))
            } else {
                read_temp_file(path)
            }
        } else {
            None
        };
    }

    // Apple Silicon SMC sensors (Aurora Linux), non-Android aarch64 only.
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    if vendor == "Apple"
        && let Some(temp) = util::macsmc_detect_temperature("/sys/class/hwmon", false)
    {
        return Some(temp);
    }

    // Default: the first hwmon whose name matches, then thermal zones,
    // then platform cputemp.N hwmon directories.
    if let Ok(dir) = std::fs::read_dir("/sys/class/hwmon/") {
        for entry in dir.flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if let Some(temp) = parse_hwmon_dir(&entry.path()) {
                return Some(temp);
            }
        }
    }
    if let Ok(dir) = std::fs::read_dir("/sys/class/thermal/") {
        for entry in dir.flatten() {
            if let Some(temp) = parse_tz_dir(&entry.path()) {
                return Some(temp);
            }
        }
    }
    if let Ok(dir) = std::fs::read_dir("/sys/devices/platform/") {
        for entry in dir.flatten() {
            if entry.file_name().to_string_lossy().starts_with("cputemp.")
                && let Some(temp) = parse_hwmon_dir(&entry.path())
            {
                return Some(temp);
            }
        }
    }
    None
}

/// The module's text value: "name (coreTypes|cores) @ freq - temp".
fn format_value(
    cpu: &CpuResult,
    options: &CpuOptions,
    ctx: &crate::format::PrintCtx,
    df: &crate::format::DisplayFormat,
) -> String {
    let mut value = String::new();
    if !cpu.name.is_empty() {
        value.push_str(&cpu.name);
    } else if !cpu.vendor.is_empty() {
        value.push_str(&cpu.vendor);
        value.push_str(" CPU");
    } else {
        value.push_str("Unknown");
    }

    // showPeCoreCount: the per-frequency core counts, sorted by descending
    // frequency, joined with "+" ("(4+2+6)"); else the online core count.
    let mut core_types = cpu.core_types.clone();
    core_types.retain(|&(count, _)| count != 0);
    if options.show_pe_core_count && !core_types.is_empty() {
        core_types.sort_by_key(|&(_, freq)| std::cmp::Reverse(freq));
        let joined = core_types
            .iter()
            .map(|&(count, _)| count.to_string())
            .collect::<Vec<_>>()
            .join("+");
        value.push_str(&format!(" ({joined})"));
    } else if cpu.cores_online > 1 {
        value.push_str(&format!(" ({})", cpu.cores_online));
    }

    let freq = if cpu.frequency_max > 0 { cpu.frequency_max } else { cpu.frequency_base };
    if freq > 0 {
        value.push_str(" @ ");
        crate::format::freq_append_num(&mut value, freq, df);
    }

    if let Some(temperature) = cpu.temperature {
        value.push_str(" - ");
        crate::format::temps_append_num(
            &mut value,
            temperature,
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
    let options = CpuOptions::from_instance(instance);
    let ctx = super::print_ctx(instance);
    let mut cpu = match detect() {
        Ok(cpu) => cpu,
        Err(_) => return Vec::new(),
    };
    if options.temp {
        cpu.temperature = detect_cpu_temp(&options, &cpu.vendor);
    }
    if cpu.vendor.is_empty() && cpu.name.is_empty() && cpu.cores_online <= 1 {
        return Vec::new();
    }
    if let Some(format) = crate::modules::entry_format(instance.entry) {
        let mut core_types = cpu.core_types.clone();
        core_types.retain(|&(count, _)| count != 0);
        let mut core_types_str = String::new();
        if options.show_pe_core_count && !core_types.is_empty() {
            core_types.sort_by_key(|&(_, freq)| std::cmp::Reverse(freq));
            core_types_str = core_types
                .iter()
                .map(|&(count, _)| count.to_string())
                .collect::<Vec<_>>()
                .join("+");
        }
        let mut freq_base = String::new();
        crate::format::freq_append_num(&mut freq_base, cpu.frequency_base, &instance.display_format);
        let mut freq_max = String::new();
        crate::format::freq_append_num(&mut freq_max, cpu.frequency_max, &instance.display_format);
        let mut temp_str = String::new();
        if let Some(temperature) = cpu.temperature {
            crate::format::temps_append_num(
                &mut temp_str,
                temperature,
                crate::format::ColorRangeConfig {
                    green: options.temp_range.green,
                    yellow: options.temp_range.yellow,
                },
                &ctx,
                &instance.display_format,
            );
        }
        let args = [
            crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&cpu.name) },
            crate::format_args::FormatArg { name: "vendor", value: crate::format_args::ArgValue::Str(&cpu.vendor) },
            crate::format_args::FormatArg { name: "cores-physical", value: crate::format_args::ArgValue::UInt(u32::from(cpu.cores_physical)) },
            crate::format_args::FormatArg { name: "cores-logical", value: crate::format_args::ArgValue::UInt(u32::from(cpu.cores_logical)) },
            crate::format_args::FormatArg { name: "cores-online", value: crate::format_args::ArgValue::UInt(u32::from(cpu.cores_online)) },
            crate::format_args::FormatArg { name: "freq-base", value: crate::format_args::ArgValue::Str(&freq_base) },
            crate::format_args::FormatArg { name: "freq-max", value: crate::format_args::ArgValue::Str(&freq_max) },
            crate::format_args::FormatArg { name: "temperature", value: crate::format_args::ArgValue::Str(&temp_str) },
            crate::format_args::FormatArg { name: "core-types", value: crate::format_args::ArgValue::Str(&core_types_str) },
            crate::format_args::FormatArg { name: "packages", value: crate::format_args::ArgValue::UInt(u32::from(cpu.packages)) },
            crate::format_args::FormatArg { name: "march", value: crate::format_args::ArgValue::Str(cpu.march.unwrap_or("")) },
            crate::format_args::FormatArg { name: "numa-nodes", value: crate::format_args::ArgValue::UInt(u32::from(cpu.numa_nodes)) },
            crate::format_args::FormatArg { name: "code-name", value: crate::format_args::ArgValue::Str(cpu.code_name.unwrap_or("")) },
            crate::format_args::FormatArg { name: "technology", value: crate::format_args::ArgValue::Str(cpu.technology.unwrap_or("")) },
        ];
        let rendered = crate::format_args::parse_format_string(
            format,
            &args,
            args.len() as u32,
            &crate::format_args::EngineEnv::new(instance),
        );
        return vec![Row::new(instance.display_name("cpu"), rendered)];
    }
    vec![Row::new(
        instance.display_name("cpu"),
        format_value(&cpu, &options, &ctx, &instance.display_format),
    )]
}

/// ffGenerateCPUJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    let options = CpuOptions::from_instance(instance);
    let mut cpu = match detect() {
        Err(error) => return JsonOutcome::Error(error.to_string()),
        Ok(cpu) => cpu,
    };
    if options.temp {
        cpu.temperature = detect_cpu_temp(&options, &cpu.vendor);
    }
    if cpu.vendor.is_empty() && cpu.name.is_empty() && cpu.cores_online <= 1 {
        return JsonOutcome::Error("No CPU detected".to_string());
    }

    let mut obj = Json::obj();
    obj.push("cpu", cpu.name.clone());
    obj.push("vendor", cpu.vendor.clone());
    if cpu.packages == 0 {
        obj.push("packages", Json::Null);
    } else {
        obj.push("packages", cpu.packages as u64);
    }

    let mut cores = Json::obj();
    cores.push("physical", cpu.cores_physical as u64);
    cores.push("logical", cpu.cores_logical as u64);
    cores.push("online", cpu.cores_online as u64);
    obj.push("cores", cores);

    let mut frequency = Json::obj();
    frequency.push("base", cpu.frequency_base as u64);
    frequency.push("max", cpu.frequency_max as u64);
    obj.push("frequency", frequency);

    let mut core_types = Json::Array(Vec::new());
    for &(count, freq) in &cpu.core_types {
        let mut core = Json::obj();
        core.push("count", count as u64);
        core.push("freq", freq as u64);
        core_types.push_value(core);
    }
    obj.push("coreTypes", core_types);

    match cpu.temperature {
        Some(temperature) => obj.push("temperature", temperature),
        None => obj.push("temperature", Json::Null),
    }
    match cpu.march {
        Some(march) => obj.push("march", march),
        None => obj.push("march", Json::Null),
    }
    if cpu.numa_nodes > 0 {
        obj.push("numaNodes", cpu.numa_nodes as u64);
    } else {
        obj.push("numaNodes", Json::Null);
    }
    match cpu.code_name {
        Some(code_name) => obj.push("codeName", code_name),
        None => obj.push("codeName", Json::Null),
    }
    match cpu.technology {
        Some(technology) => obj.push("technology", technology),
        None => obj.push("technology", Json::Null),
    }
    JsonOutcome::Result(obj)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_vendor_spelling_matches_upstream() {
        assert_eq!(normalise_android_vendor("QTI"), "Qualcomm");
        assert_eq!(normalise_android_vendor("mediatek"), "MediaTek");
        assert_eq!(normalise_android_vendor("MEDIATEK"), "MediaTek");
        assert_eq!(normalise_android_vendor("samsung"), "Samsung");
        assert_eq!(normalise_android_vendor("Qualcomm"), "Qualcomm");
        assert_eq!(normalise_android_vendor(""), "");
    }
}
