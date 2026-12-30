//! `vulkan` module: the Vulkan API version, driver and physical devices,
//! ported from detection/vulkan/vulkan.c. Upstream dlopens libvulkan and
//! enumerates devices itself; this port runs vulkaninfo (full text dump)
//! and parses the per-GPU properties, driver properties and memory heaps
//! out of it. The newest device API version wins and its driver name/info
//! form the value, while every non-CPU device joins the result with its
//! memory heaps. Software rasterizers (PHYSICAL_DEVICE_TYPE_CPU) are
//! skipped; when only those remain the instance version prints with a
//! " [Software only]" suffix.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::{
        Row,
        gpu::{GpuResult, GPU_TYPE_DISCRETE, GPU_TYPE_INTEGRATED, GPU_TYPE_UNKNOWN, gpu_vulkan_json},
    },
    process::{self, OutputStream, StdinMode},
};

/// ffVersionToPretty: zero trailing components are dropped.
fn version_pretty(version: (u32, u32, u32)) -> String {
    let mut out = String::new();
    if version.0 > 0 || version.1 > 0 || version.2 > 0 {
        out.push_str(&version.0.to_string());
    }
    if version.1 > 0 || version.2 > 0 {
        out.push('.');
        out.push_str(&version.1.to_string());
    }
    if version.2 > 0 {
        out.push('.');
        out.push_str(&version.2.to_string());
    }
    out
}

fn version_newer(candidate: (u32, u32, u32), current: (u32, u32, u32)) -> bool {
    candidate > current
}

/// Parse a dotted version into (major, minor, patch); missing parts are 0.
fn parse_version_triple(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.trim().split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let patch: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

/// applyDriverName: name plus [info], dropping multiline infos.
fn driver_string(name: &str, info: &str) -> String {
    if name.is_empty() {
        return String::new();
    }
    let mut driver = name.to_string();
    if !info.is_empty() && !info.contains('\n') {
        driver.push_str(" [");
        driver.push_str(info);
        driver.push(']');
    }
    driver
}

pub struct VulkanResult {
    api_version: String,
    conformance_version: String,
    instance_version: String,
    driver: String,
    gpus: Vec<GpuResult>,
}

fn finalize(result: &mut VulkanResult, instance: (u32, u32, u32), api: (u32, u32, u32), conformance: (u32, u32, u32)) {
    result.instance_version = version_pretty(instance);
    result.api_version = version_pretty(api);
    result.conformance_version = version_pretty(conformance);
}

#[derive(Default)]
struct RawDevice {
    api: (u32, u32, u32),
    vendor_id: u16,
    device_id: u32,
    device_type: String,
    name: String,
    driver_name: String,
    driver_info: String,
    conformance: (u32, u32, u32),
    /// (size bytes, device-local flag) per memory heap.
    heaps: Vec<(u64, bool)>,
}

/// Parse vulkaninfo full-text output: the instance version line plus one
/// RawDevice per GPU block (properties, driver properties, memory heaps).
fn parse_vulkaninfo(text: &str) -> (Option<(u32, u32, u32)>, Vec<RawDevice>) {
    let mut instance = None;
    let mut devices: Vec<RawDevice> = Vec::new();
    let mut current: Option<RawDevice> = None;
    let mut in_conformance = false;
    let mut conformance = (0u32, 0u32, 0u32);
    let mut in_heaps = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if instance.is_none()
            && let Some(rest) = trimmed.strip_prefix("Vulkan Instance Version:")
        {
            instance = parse_version_triple(rest);
            continue;
        }
        // GPU block header at column 0, e.g. GPU0:
        if !line.starts_with(|c: char| c.is_whitespace())
            && trimmed.starts_with("GPU")
            && trimmed.ends_with(':')
            && trimmed[3..trimmed.len() - 1].chars().all(|c| c.is_ascii_digit())
        {
            if let Some(dev) = current.take() {
                devices.push(dev);
            }
            current = Some(RawDevice::default());
            in_conformance = false;
            conformance = (0, 0, 0);
            in_heaps = false;
            continue;
        }
        let Some(dev) = current.as_mut() else {
            continue;
        };
        if trimmed.starts_with("memoryHeaps[") {
            in_heaps = true;
            dev.heaps.push((0, false));
            continue;
        }
        if trimmed.starts_with("memoryHeaps:") {
            in_heaps = true;
            continue;
        }
        if trimmed.starts_with("memoryTypes:") {
            in_heaps = false;
            continue;
        }
        if in_heaps {
            if trimmed.starts_with("memoryHeaps[") {
                dev.heaps.push((0, false));
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("size")
                && let Some(eq) = rest.find('=')
                && let Some(heap) = dev.heaps.last_mut()
            {
                let size_text = rest[eq + 1..].trim();
                let first = size_text.split_whitespace().next().unwrap_or("");
                if let Ok(size) = first.parse::<u64>() {
                    heap.0 = size;
                }
                continue;
            }
            if trimmed.contains("MEMORY_HEAP_DEVICE_LOCAL_BIT")
                && let Some(heap) = dev.heaps.last_mut()
            {
                heap.1 = true;
            }
            continue;
        }
        if trimmed.starts_with("conformanceVersion") && !trimmed.contains('=') {
            in_conformance = true;
            conformance = (0, 0, 0);
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if in_conformance {
            match key {
                "major" => conformance.0 = value.parse().unwrap_or(0),
                "minor" => conformance.1 = value.parse().unwrap_or(0),
                "patch" => {
                    conformance.2 = value.parse().unwrap_or(0);
                    dev.conformance = conformance;
                    in_conformance = false;
                },
                "subminor" => {},
                _ => {
                    dev.conformance = conformance;
                    in_conformance = false;
                },
            }
            if in_conformance {
                continue;
            }
            // Fall through only for unrelated keys after conformance ends;
            // the conformance sub-keys themselves are consumed above.
            if matches!(key, "major" | "minor" | "subminor" | "patch") {
                continue;
            }
        }
        match key {
            "apiVersion" => {
                if let Some(version) = parse_version_triple(value.split_whitespace().next().unwrap_or("")) {
                    dev.api = version;
                }
            },
            "vendorID" => {
                dev.vendor_id = u16::from_str_radix(value.trim_start_matches("0x"), 16).unwrap_or(0);
            },
            "deviceID" => {
                dev.device_id = u32::from_str_radix(value.trim_start_matches("0x"), 16).unwrap_or(0);
            },
            "deviceType" => dev.device_type = value.to_string(),
            "deviceName" => dev.name = value.to_string(),
            "driverName" => dev.driver_name = value.to_string(),
            "driverInfo" => dev.driver_info = value.to_string(),
            "conformanceVersion" => {
                in_conformance = true;
                conformance = (0, 0, 0);
            },
            _ => {},
        }
    }
    if let Some(dev) = current.take() {
        devices.push(dev);
    }
    (instance, devices)
}

/// detectVulkan.
fn detect(timeout_ms: i32) -> Result<VulkanResult, &'static str> {
    let output = process::run(&["vulkaninfo"], OutputStream::Stdout, StdinMode::Null, timeout_ms);
    let output = match output {
        Ok(output) => output,
        // No vulkaninfo: keep upstream's loader error string so the
        // hidden error row and JSON error match without Vulkan.
        Err(_) => return Err("dlopen(libvulkan.so) failed"),
    };
    if !output.status.success() {
        return Err("ffvkCreateInstance() failed: unknown error");
    }
    let text = String::from_utf8_lossy(&output.output);
    let (instance_opt, devices) = parse_vulkaninfo(&text);

    let mut result = VulkanResult {
        api_version: String::new(),
        conformance_version: String::new(),
        instance_version: String::new(),
        driver: String::new(),
        gpus: Vec::new(),
    };
    let mut max_api = (0u32, 0u32, 0u32);
    let mut max_conformance = (0u32, 0u32, 0u32);
    for dev in &devices {
        // Software rasterizers are not physical GPUs.
        if dev.device_type == "PHYSICAL_DEVICE_TYPE_CPU" {
            continue;
        }
        if version_newer(dev.api, max_api) {
            max_api = dev.api;
            result.driver = driver_string(&dev.driver_name, &dev.driver_info);
        }
        if version_newer(dev.conformance, max_conformance) {
            max_conformance = dev.conformance;
        }
        // One entry per deviceId.
        if result.gpus.iter().any(|gpu| gpu.device_id == u64::from(dev.device_id)) {
            continue;
        }
        let gpu_type = match dev.device_type.as_str() {
            "PHYSICAL_DEVICE_TYPE_DISCRETE_GPU" => GPU_TYPE_DISCRETE,
            // Virtual GPUs are hypervisor devices; integrated.
            "PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU" | "PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU" => {
                GPU_TYPE_INTEGRATED
            },
            _ => GPU_TYPE_UNKNOWN,
        };
        let mut gpu = GpuResult {
            platform_api: format!("Vulkan {}", version_pretty(dev.api)),
            device_id: u64::from(dev.device_id),
            name: dev.name.clone(),
            gpu_type,
            vendor: crate::modules::gpu::vendor_string(dev.vendor_id).unwrap_or_default().to_string(),
            // The driver field carries the raw driverInfo, unlike the
            // module-level driver name [info] form.
            driver: dev.driver_info.clone(),
            dedicated_total: Some(0),
            shared_total: Some(0),
            ..GpuResult::default()
        };
        for (size, device_local) in &dev.heaps {
            let vmem = if gpu_type == GPU_TYPE_DISCRETE && *device_local {
                &mut gpu.dedicated_total
            } else {
                &mut gpu.shared_total
            };
            *vmem = Some(vmem.unwrap_or(0) + *size);
        }
        result.gpus.push(gpu);
    }

    // If the instance version line is missing the implementation is
    // treated as 1.0, like the dlopen path's fallback.
    let instance_version = instance_opt.unwrap_or((1, 0, 0));
    finalize(&mut result, instance_version, max_api, max_conformance);
    Ok(result)
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let Ok(result) = detect(instance.processing_timeout) else {
        // The detection error rows are hidden by default.
        return Vec::new();
    };

    if let Some(format) = crate::modules::entry_format(instance.entry) {
        let args = [
            crate::format_args::FormatArg { name: "driver", value: crate::format_args::ArgValue::Str(&result.driver) },
            crate::format_args::FormatArg { name: "api-version", value: crate::format_args::ArgValue::Str(&result.api_version) },
            crate::format_args::FormatArg { name: "conformance-version", value: crate::format_args::ArgValue::Str(&result.conformance_version) },
            crate::format_args::FormatArg { name: "instance-version", value: crate::format_args::ArgValue::Str(&result.instance_version) },
        ];
        let value = crate::format_args::parse_format_string(
            format,
            &args,
            args.len() as u32,
            &crate::format_args::EngineEnv::new(instance),
        );
        return vec![Row::new(instance.display_name("vulkan"), value)];
    }
    let value = if result.api_version.is_empty() {
        // No non-CPU device: both the device api version and the driver
        // stay empty, so the instance version prints with the marker.
        format!("{} [Software only]", result.instance_version)
    } else {
        let mut value = result.api_version;
        if !result.driver.is_empty() {
            value.push_str(" - ");
            value.push_str(&result.driver);
        }
        value
    };
    vec![Row::new(instance.display_name("vulkan"), value)]
}

/// ffGenerateVulkanJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    match detect(instance.processing_timeout) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(result) => {
            let mut obj = Json::obj();
            obj.push("apiVersion", result.api_version);
            obj.push("conformanceVersion", result.conformance_version);
            obj.push("instanceVersion", result.instance_version);
            obj.push("driver", result.driver);
            let mut gpus = Json::Array(Vec::new());
            for gpu in &result.gpus {
                gpus.push_value(gpu_vulkan_json(gpu));
            }
            obj.push("gpus", gpus);
            JsonOutcome::Result(obj)
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pretty_drops_trailing_zeros() {
        assert_eq!(super::version_pretty((1, 4, 357)), "1.4.357");
        assert_eq!(super::version_pretty((1, 0, 0)), "1");
        assert_eq!(super::version_pretty((2, 0, 0)), "2");
        assert_eq!(super::version_pretty((0, 0, 0)), "");
    }

    #[test]
    fn parses_vulkaninfo_blocks() {
        let text = "Vulkan Instance Version: 1.4.363

GPU0:
\tapiVersion = 1.4.357 (4211045)
\tvendorID = 0x10de
\tdeviceID = 0x2508
\tdeviceType = PHYSICAL_DEVICE_TYPE_DISCRETE_GPU
\tdeviceName = NVIDIA GeForce RTX 3050 OEM
\tdriverName = NVIDIA
\tdriverInfo = 620.85.02
\tconformanceVersion:
\t\tmajor = 1
\t\tminor = 4
\t\tsubminor = 3
\t\tpatch = 3
VkPhysicalDeviceMemoryProperties:
\tmemoryHeaps[0]:
\t\tsize = 8589934592 (0x200000000) (8.00 GiB)
\t\tflags: count = 1
\t\t\tMEMORY_HEAP_DEVICE_LOCAL_BIT
";
        let (instance, devices) = super::parse_vulkaninfo(text);
        assert_eq!(instance, Some((1, 4, 363)));
        assert_eq!(devices.len(), 1);
        let dev = &devices[0];
        assert_eq!(dev.api, (1, 4, 357));
        assert_eq!(dev.vendor_id, 0x10de);
        assert_eq!(dev.device_id, 0x2508);
        assert_eq!(dev.name, "NVIDIA GeForce RTX 3050 OEM");
        assert_eq!(dev.conformance, (1, 4, 3));
        assert_eq!(dev.heaps, vec![(8589934592, true)]);
    }
}
