//! `opencl` module: the OpenCL platform and its GPU devices, ported from
//! detection/opencl/opencl.c. Upstream dlopens libOpenCL; this port runs
//! clinfo and parses its text output. The newest platform version (the
//! same lexicographic comparison upstream performs) forms the version,
//! and every GPU device of every platform joins the result. The device
//! id has no subprocess equivalent (upstream reports the device handle),
//! so a sequential index is reported instead.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::{Row, gpu::GpuResult},
};

#[cfg(any(target_os = "linux", target_os = "android"))]
mod opencl_ffi;

/// Strips a case-insensitive "OpenCL " prefix and surrounding spaces.
#[allow(dead_code)]
fn version_pretty(buffer: &str) -> &str {
    let mut text = buffer;
    if text.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("OpenCL ")) {
        text = &text[7..];
    }
    text.trim_matches(' ')
}

struct OpenClResult {
    version: String,
    name: String,
    vendor: String,
    gpus: Vec<GpuResult>,
}

#[allow(dead_code)]
#[derive(Default)]
struct RawPlatform {
    name: String,
    vendor: String,
    version_raw: String,
}

/// Split a clinfo line into (key, value): either "Key: value" or the
/// aligned "Key     value" columns clinfo prints.
#[allow(dead_code)]
fn split_key_value(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if let Some((key, value)) = line.split_once(": ") {
        return Some((key.trim(), value.trim()));
    }
    let mut chars = line.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == ' ' && chars.peek().is_some_and(|(_, next)| *next == ' ') {
            let key = line[..i].trim();
            let value = line[i..].trim_start();
            return (!key.is_empty() && !value.is_empty()).then_some((key, value));
        }
    }
    None
}

/// Parse clinfo text output into the OpenClResult, mirroring the dlopen
/// walk: newest platform version wins (lexicographic on the raw string
/// against the stored pretty version), GPU devices from all platforms.
#[allow(dead_code)]
fn parse_clinfo(text: &str) -> OpenClResult {
    let mut result = OpenClResult {
        version: String::new(),
        name: String::new(),
        vendor: String::new(),
        gpus: Vec::new(),
    };
    let mut platform = RawPlatform::default();
    let mut device: Option<GpuResult> = None;
    let mut pending_mem: Option<u64> = None;
    let mut device_index: u64 = 0;

    fn flush_platform(result: &mut OpenClResult, platform: &RawPlatform) {
        if !platform.version_raw.is_empty() && result.version.as_str() < platform.version_raw.as_str() {
            result.version = version_pretty(&platform.version_raw).to_string();
            result.name = platform.name.clone();
            result.vendor = platform.vendor.clone();
        }
    }
    fn finish_device(result: &mut OpenClResult, device: &mut Option<GpuResult>, pending_mem: &mut Option<u64>) {
        if let Some(mut dev) = device.take() {
            if let Some(size) = pending_mem.take() {
                match dev.gpu_type {
                    super::gpu::GPU_TYPE_INTEGRATED => dev.shared_total = Some(size),
                    super::gpu::GPU_TYPE_DISCRETE => dev.dedicated_total = Some(size),
                    _ => {},
                }
            }
            if !dev.name.is_empty() {
                result.gpus.push(dev);
            }
        }
    }

    for raw_line in text.lines() {
        let Some((key, value)) = split_key_value(raw_line) else {
            continue;
        };
        match key {
            "Platform Name" => {
                finish_device(&mut result, &mut device, &mut pending_mem);
                flush_platform(&mut result, &platform);
                platform = RawPlatform { name: value.to_string(), ..RawPlatform::default() };
            },
            "Platform Vendor" => platform.vendor = value.to_string(),
            "Platform Version" => platform.version_raw = value.to_string(),
            "Device Type" => {
                finish_device(&mut result, &mut device, &mut pending_mem);
                if value.contains("GPU") && !value.contains("ALL") {
                    device_index += 1;
                    device = Some(GpuResult {
                        device_id: device_index,
                        platform_api: "OpenCL".to_string(),
                        ..GpuResult::default()
                    });
                }
            },
            _ => {
                let Some(dev) = device.as_mut() else {
                    continue;
                };
                match key {
                    "Name" => dev.name = value.to_string(),
                    "Vendor ID" => {
                        if let Ok(id) = u32::from_str_radix(value.trim().trim_start_matches("0x"), 16)
                            && let Some(vendor) = super::gpu::vendor_string(id as u16)
                        {
                            dev.vendor = vendor.to_string();
                        }
                    },
                    "Vendor" => {
                        if dev.vendor.is_empty() {
                            dev.vendor = value.to_string();
                        }
                    },
                    "Driver Version" => {
                        dev.driver = match value.split_once(' ') {
                            Some((_, version)) => version.to_string(),
                            None => value.to_string(),
                        };
                    },
                    "Version" => dev.platform_api = value.to_string(),
                    "Max compute units" => dev.core_count = value.parse().ok(),
                    "Max clock frequency" => dev.frequency = value.parse().unwrap_or(0),
                    "Global memory size" => {
                        let first = value.split_whitespace().next().unwrap_or("");
                        pending_mem = first.parse().ok();
                    },
                    "Host unified memory" => {
                        dev.gpu_type = if value.eq_ignore_ascii_case("yes") {
                            super::gpu::GPU_TYPE_INTEGRATED
                        } else {
                            super::gpu::GPU_TYPE_DISCRETE
                        };
                    },
                    _ => {},
                }
            },
        }
    }
    finish_device(&mut result, &mut device, &mut pending_mem);
    flush_platform(&mut result, &platform);
    result
}

/// detectOpenCL via libOpenCL (the clinfo parser stays as the fallback
/// for platforms without the quarantined FFI bridge).
fn detect(timeout_ms: i32) -> Result<OpenClResult, &'static str> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let _ = timeout_ms;
        let result = opencl_ffi::detect()?;
        Ok(OpenClResult {
            version: result.version,
            name: result.name,
            vendor: result.vendor,
            gpus: result.gpus,
        })
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        let output = crate::process::run(
            &["clinfo"],
            crate::process::OutputStream::Stdout,
            crate::process::StdinMode::Null,
            timeout_ms,
        );
        let output = match output {
            Ok(output) => output,
            Err(_) => return Err("dlopen(libOpenCL.so) failed"),
        };
        let text = String::from_utf8_lossy(&output.output).into_owned();
        let result = parse_clinfo(&text);
        if result.version.is_empty() && result.gpus.is_empty() {
            return Err("clGetPlatformIDs returned 0 platforms");
        }
        Ok(result)
    }
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let Ok(result) = detect(instance.processing_timeout) else {
        // The detection error rows are hidden by default.
        return Vec::new();
    };
    if let Some(format) = crate::modules::entry_format(instance.entry) {
        let args = [
            crate::format_args::FormatArg { name: "version", value: crate::format_args::ArgValue::Str(&result.version) },
            crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&result.name) },
            crate::format_args::FormatArg { name: "vendor", value: crate::format_args::ArgValue::Str(&result.vendor) },
        ];
        let value = crate::format_args::parse_format_string(
            format,
            &args,
            args.len() as u32,
            &crate::format_args::EngineEnv::new(instance),
        );
        return vec![Row::new(instance.display_name("opencl"), value)];
    }
    vec![Row::new(instance.display_name("opencl"), result.version)]
}

/// ffGenerateOpenCLJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    match detect(instance.processing_timeout) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(result) => {
            let mut obj = Json::obj();
            obj.push("version", result.version);
            obj.push("name", result.name);
            obj.push("vendor", result.vendor);

            let mut gpus = Json::Array(Vec::new());
            for gpu in &result.gpus {
                gpus.push_value(super::gpu::gpu_opencl_json(gpu));
            }
            obj.push("gpus", gpus);
            JsonOutcome::Result(obj)
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn strips_prefix_and_spaces() {
        assert_eq!(super::version_pretty("OpenCL 3.0 CUDA"), "3.0 CUDA");
        assert_eq!(super::version_pretty("opencl 2.1"), "2.1");
        assert_eq!(super::version_pretty("1.2"), "1.2");
        assert_eq!(super::version_pretty("OpenCL  3.0 "), "3.0");
    }

    #[test]
    fn parses_clinfo_aligned_output() {
        let text = "Number of platforms                         1\n  Platform Name                               NVIDIA CUDA\n  Platform Vendor                             NVIDIA Corporation\n  Platform Version                            OpenCL 3.0 CUDA 13.5\nNumber of devices                           1\n  Device Type                               CL_DEVICE_TYPE_GPU\n  Name                                      NVIDIA GeForce RTX 3050 OEM\n  Vendor ID                                 10de\n  Driver Version                            CUDA 620.85.02\n  Version                                   OpenCL 3.0 CUDA\n  Max compute units                         18\n  Max clock frequency                       1755\n  Host unified memory                       No\n  Global memory size                        8241086464 (7.67 GiB)\n";
        let result = super::parse_clinfo(text);
        assert_eq!(result.version, "3.0 CUDA 13.5");
        assert_eq!(result.name, "NVIDIA CUDA");
        assert_eq!(result.vendor, "NVIDIA Corporation");
        assert_eq!(result.gpus.len(), 1);
        let gpu = &result.gpus[0];
        assert_eq!(gpu.name, "NVIDIA GeForce RTX 3050 OEM");
        assert_eq!(gpu.vendor, "NVIDIA");
        assert_eq!(gpu.driver, "620.85.02");
        assert_eq!(gpu.platform_api, "OpenCL 3.0 CUDA");
        assert_eq!(gpu.core_count, Some(18));
        assert_eq!(gpu.frequency, 1755);
        assert_eq!(gpu.dedicated_total, Some(8241086464));
    }
}
