#![allow(unsafe_code)]
//! Quarantined DRM ioctl for the Aurora GPU driver, ported from
//! detection/gpu/gpu_drm.c's ffDrmDetectAurora and aurora_drm.h.

#![cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
#![cfg(target_os = "linux")]

use std::os::fd::AsRawFd;

use super::GpuResult;

const DRM_IOCTL_AURORA_GET_INFO: libc::c_ulong = 0xC2A8_6440;

#[repr(C)]
#[derive(Clone, Copy)]
struct DrmAuroraDeviceInfo {
    size: u32,
    flags: u32,
    gpu_generation: u32,
    gpu_variant: u32,
    gpu_revision: u32,
    hal_generation: u32,
    chip_id: u32,
    sched_tier: u32,
    fw_abi_major: u32,
    fw_abi_minor: u32,
    fw_abi_patch: u32,
    pad0: u32,
    num_dies: u32,
    num_clusters_total: u32,
    num_cores_per_cluster: u32,
    num_cores_total: u32,
    core_masks: [u64; 64],
    vm_page_size: u32,
    max_tile_buffer_bytes: u32,
    vm_start: u64,
    vm_end: u64,
    vm_kernel_min_size: u64,
    sparse_ro_offset: u64,
    max_queues: u32,
    max_in_flight: u32,
    max_mesh_workgroups: u32,
    min_submit_ring_bytes: u32,
    max_submit_ring_bytes: u32,
    default_submit_ring_bytes: u32,
    memory_limit: u64,
    client_memory_limit: u64,
    timestamp_freq_hz: u64,
    caps: u64,
    feat_compat: u64,
}

impl Default for DrmAuroraDeviceInfo {
    fn default() -> Self {
        // SAFETY: all fields are plain integers/arrays.
        unsafe { std::mem::zeroed() }
    }
}

/// ffDrmDetectAurora: returns false when the ioctl fails.
pub(super) fn detect(gpu: &mut GpuResult, render_path: &str) -> bool {
    let Ok(file) = std::fs::OpenOptions::new().read(true).open(render_path) else {
        return false;
    };
    let mut info = DrmAuroraDeviceInfo { size: std::mem::size_of::<DrmAuroraDeviceInfo>() as u32, ..Default::default() };
    let result = unsafe { libc::ioctl(file.as_raw_fd(), DRM_IOCTL_AURORA_GET_INFO as _, &mut info) };
    if result < 0 {
        return false;
    }
    if info.num_clusters_total <= 64 {
        let mut cores = 0i32;
        for mask in &info.core_masks[..info.num_clusters_total as usize] {
            cores += mask.count_ones() as i32;
        }
        gpu.core_count = Some(cores);
    }
    gpu.device_id = (1u64 << 63) | u64::from(info.chip_id);
    if info.memory_limit > 0 {
        gpu.shared_total = Some(info.memory_limit);
    }
    if gpu.name.is_empty() {
        let variant = match info.gpu_variant as u8 {
            b'G' => "",
            b'P' | b'S' => " Pro",
            b'C' => " Max",
            b'D' => " Ultra",
            _ => " Unknown",
        };
        let variant_char = char::from_u32(info.gpu_variant).unwrap_or('?');
        gpu.name = format!(
            "Apple M{}{} (G{}{} {:02X})",
            info.gpu_generation as i64 - 12,
            variant,
            info.gpu_generation,
            variant_char,
            info.gpu_revision + 0xA0
        );
    }
    true
}
