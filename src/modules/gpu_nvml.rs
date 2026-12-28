//! NVML backend for the proprietary NVIDIA driver, ported from
//! detection/gpu/gpu_nvidia.c. Upstream dlopens libnvidia-ml; this port
//! queries nvidia-smi once (cached) and matches rows by PCI bus id.
//! Fields nvidia-smi cannot report (NVML brand, GPU core count) stay
//! unset where the dlopen version filled them.

use std::sync::OnceLock;

use super::GpuResult;

/// One parsed nvidia-smi row (fields in query order).
struct NvmlRow {
    bus_id: (u64, u64, u64, u64),
    name: String,
    index: Option<u32>,
    temperature: Option<f64>,
    /// Memory total/used in bytes (nvidia-smi reports MiB).
    memory_total: Option<u64>,
    memory_used: Option<u64>,
    max_clock_mhz: u32,
    utilization_pct: Option<f64>,
    pcie_max: (u16, u16),
    pcie_curr: (u16, u16),
}

fn parse_bus_id(text: &str) -> Option<(u64, u64, u64, u64)> {
    let (domain, rest) = text.split_once(':')?;
    let (bus, device) = rest.split_once(':')?;
    let (dev, func) = device.split_once('.')?;
    Some((
        u64::from_str_radix(domain, 16).ok()?,
        u64::from_str_radix(bus, 16).ok()?,
        u64::from_str_radix(dev, 16).ok()?,
        func.parse().ok()?,
    ))
}

fn parse_u64(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// Parse `nvidia-smi --query-gpu=... --format=csv,noheader,nounits`
/// output. Columns: index, pci.bus_id, name, temperature.gpu,
/// memory.total, memory.used, clocks.max.graphics, utilization.gpu,
/// pcie.link.gen.max, pcie.link.width.max, pcie.link.gen.current,
/// pcie.link.width.current.
fn parse_nvidia_smi_csv(text: &str) -> Vec<NvmlRow> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split(',').collect();
        if cols.len() != 12 {
            continue;
        }
        let Some(bus_id) = parse_bus_id(cols[1].trim()) else {
            continue;
        };
        let mib = |i: usize| parse_u64(cols[i]).map(|v| v * 1024 * 1024);
        rows.push(NvmlRow {
            bus_id,
            name: cols[2].trim().to_string(),
            index: parse_u64(cols[0]).and_then(|v| u32::try_from(v).ok()),
            temperature: cols[3].trim().parse::<f64>().ok(),
            memory_total: mib(4),
            memory_used: mib(5),
            max_clock_mhz: parse_u64(cols[6]).unwrap_or(0) as u32,
            utilization_pct: cols[7].trim().parse::<f64>().ok(),
            pcie_max: (
                parse_u64(cols[8]).unwrap_or(0) as u16,
                parse_u64(cols[9]).unwrap_or(0) as u16,
            ),
            pcie_curr: (
                parse_u64(cols[10]).unwrap_or(0) as u16,
                parse_u64(cols[11]).unwrap_or(0) as u16,
            ),
        });
    }
    rows
}

/// All NVIDIA GPUs from one cached nvidia-smi invocation.
fn nvml_rows() -> &'static [NvmlRow] {
    static ROWS: OnceLock<Vec<NvmlRow>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let output = crate::process::run(
            &[
                "nvidia-smi",
                "--query-gpu=index,pci.bus_id,name,temperature.gpu,memory.total,memory.used,clocks.max.graphics,utilization.gpu,pcie.link.gen.max,pcie.link.width.max,pcie.link.gen.current,pcie.link.width.current",
                "--format=csv,noheader,nounits",
            ],
            crate::process::OutputStream::Stdout,
            crate::process::StdinMode::Null,
            crate::process::timeout_ms(),
        );
        match output {
            Ok(output) if output.status.success() => {
                parse_nvidia_smi_csv(&String::from_utf8_lossy(&output.output))
            },
            _ => Vec::new(),
        }
    })
}

/// ffDetectNvidiaGpuInfo with the bus-id condition. The error return is
/// deliberately dropped: upstream's gpu_linux.c caller ignores it too.
pub(crate) fn detect(
    gpu: &mut GpuResult,
    bus_id: (u64, u64, u64, u64),
    temp: bool,
    driver_specific: bool,
) {
    let Some(row) = nvml_rows().iter().find(|row| row.bus_id == bus_id) else {
        return;
    };

    if let Some(index) = row.index {
        gpu.index = Some(index);
    }
    if temp && let Some(temperature) = row.temperature {
        gpu.temperature = Some(temperature);
    }
    if driver_specific {
        if let (Some(total), Some(used)) = (row.memory_total, row.memory_used) {
            gpu.dedicated_total = Some(total);
            gpu.dedicated_used = Some(used);
        }
        if row.max_clock_mhz != 0 {
            gpu.frequency = row.max_clock_mhz;
        }
        if let Some(utilization) = row.utilization_pct {
            gpu.core_usage = Some(utilization);
        }
        gpu.pcie_max = row.pcie_max;
        gpu.pcie_curr = row.pcie_curr;
    }
    if !row.name.is_empty() {
        gpu.name = row.name.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_bus_id, parse_nvidia_smi_csv};

    #[test]
    fn parses_nvidia_smi_rows() {
        let text = "0, 00000000:01:00.0, NVIDIA GeForce RTX 4070, 55, 12282, 1234, 2610, 12, 4, 16, 4, 16\n1, 00000000:02:00.0, Tesla T4, N/A, 15360, 0, 1980, 0, 3, 16, 3, 16\n";
        let rows = parse_nvidia_smi_csv(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "NVIDIA GeForce RTX 4070");
        assert_eq!(rows[0].bus_id, (0, 1, 0, 0));
        assert_eq!(rows[0].temperature, Some(55.0));
        assert_eq!(rows[0].memory_total, Some(12282 * 1024 * 1024));
        assert_eq!(rows[0].max_clock_mhz, 2610);
        assert_eq!(rows[0].pcie_max, (4, 16));
        assert_eq!(rows[1].temperature, None);
    }

    #[test]
    fn parses_bus_ids() {
        assert_eq!(parse_bus_id("00000000:0a:1f.3"), Some((0, 10, 31, 3)));
        assert_eq!(parse_bus_id("0001:0a:1f.3"), Some((1, 10, 31, 3)));
        assert_eq!(parse_bus_id("junk"), None);
    }
}
