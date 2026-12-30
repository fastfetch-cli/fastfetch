#![allow(unsafe_code)]
//! Quarantined libOpenCL FFI for `opencl`, ported from opencl.c: the
//! libOpenCL.so.1 loader, clGetPlatformIDs/Info, clGetDeviceIDs/Info walk
//! and the GPU device fields fastfetch reports.

use std::ffi::{CString, c_int, c_uint, c_ulong, c_void};

type ClGetPlatformIdsFn =
    unsafe extern "C" fn(c_uint, *mut *mut c_void, *mut c_uint) -> c_int;
type ClGetPlatformInfoFn =
    unsafe extern "C" fn(*mut c_void, c_uint, usize, *mut c_void, *mut usize) -> c_int;
type ClGetDeviceIdsFn =
    unsafe extern "C" fn(*mut c_void, c_ulong, c_uint, *mut *mut c_void, *mut c_uint) -> c_int;
type ClGetDeviceInfoFn =
    unsafe extern "C" fn(*mut c_void, c_uint, usize, *mut c_void, *mut usize) -> c_int;

const CL_SUCCESS: c_int = 0;
const CL_PLATFORM_NOT_FOUND_KHR: c_int = -1001;
const CL_INVALID_VALUE: c_int = -30;
const CL_OUT_OF_HOST_MEMORY: c_int = -6;

const CL_PLATFORM_VERSION: c_uint = 0x0901;
const CL_PLATFORM_NAME: c_uint = 0x0902;
const CL_PLATFORM_VENDOR: c_uint = 0x0903;

const CL_DEVICE_TYPE_GPU: c_ulong = 1 << 2;
const CL_DEVICE_VENDOR_ID: c_uint = 0x1001;
const CL_DEVICE_MAX_COMPUTE_UNITS: c_uint = 0x1002;
const CL_DEVICE_MAX_CLOCK_FREQUENCY: c_uint = 0x100C;
const CL_DEVICE_GLOBAL_MEM_SIZE: c_uint = 0x101F;
const CL_DEVICE_NAME: c_uint = 0x102B;
const CL_DEVICE_VENDOR: c_uint = 0x102C;
const CL_DRIVER_VERSION: c_uint = 0x102D;
const CL_DEVICE_VERSION: c_uint = 0x102F;
const CL_DEVICE_HOST_UNIFIED_MEMORY: c_uint = 0x1035;

pub(super) struct FfiResult {
    pub version: String,
    pub name: String,
    pub vendor: String,
    pub gpus: Vec<super::super::gpu::GpuResult>,
}

fn sym(handle: *mut c_void, name: &str) -> *mut c_void {
    match CString::new(name) {
        Ok(name) => unsafe { libc::dlsym(handle, name.as_ptr()) },
        Err(_) => std::ptr::null_mut(),
    }
}

fn fntype<T>(ptr: *mut c_void) -> Option<T> {
    if ptr.is_null() || std::mem::size_of::<T>() != std::mem::size_of::<*mut c_void>() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&ptr) })
}

struct Lib(*mut c_void);
impl Drop for Lib {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { libc::dlclose(self.0) };
        }
    }
}

struct Api {
    _lib: Lib,
    get_platform_ids: ClGetPlatformIdsFn,
    get_platform_info: ClGetPlatformInfoFn,
    get_device_ids: ClGetDeviceIdsFn,
    get_device_info: ClGetDeviceInfoFn,
}

impl Api {
    fn load() -> Option<Self> {
        let handle = CString::new("libOpenCL.so.1")
            .ok()
            .or_else(|| CString::new("libOpenCL.so").ok())?;
        let raw = unsafe { libc::dlopen(handle.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
        if raw.is_null() {
            return None;
        }
        let lib = Lib(raw);
        Some(Self {
            _lib: lib,
            get_platform_ids: fntype(sym(raw, "clGetPlatformIDs"))?,
            get_platform_info: fntype(sym(raw, "clGetPlatformInfo"))?,
            get_device_ids: fntype(sym(raw, "clGetDeviceIDs"))?,
            get_device_info: fntype(sym(raw, "clGetDeviceInfo"))?,
        })
    }
}

fn string_info(
    get_info: ClGetDeviceInfoFn,
    object: *mut c_void,
    param: c_uint,
) -> Option<String> {
    let mut buffer = [0u8; 1024];
    let status = unsafe {
        get_info(
            object,
            param,
            buffer.len(),
            buffer.as_mut_ptr().cast(),
            std::ptr::null_mut(),
        )
    };
    if status != CL_SUCCESS {
        return None;
    }
    let end = buffer.iter().position(|&byte| byte == 0).unwrap_or(buffer.len());
    Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
}

fn platform_string(api: &Api, platform: *mut c_void, param: c_uint) -> Option<String> {
    let mut buffer = [0u8; 1024];
    let status = unsafe {
        (api.get_platform_info)(
            platform,
            param,
            buffer.len(),
            buffer.as_mut_ptr().cast(),
            std::ptr::null_mut(),
        )
    };
    if status != CL_SUCCESS {
        return None;
    }
    let end = buffer.iter().position(|&byte| byte == 0).unwrap_or(buffer.len());
    Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
}

fn device_value<T: Copy>(
    api: &Api,
    device: *mut c_void,
    param: c_uint,
) -> Option<T> {
    let mut value = std::mem::MaybeUninit::<T>::zeroed();
    let status = unsafe {
        (api.get_device_info)(
            device,
            param,
            std::mem::size_of::<T>(),
            value.as_mut_ptr().cast(),
            std::ptr::null_mut(),
        )
    };
    (status == CL_SUCCESS).then(|| unsafe { value.assume_init() })
}

fn detect_inner(api: &Api) -> Result<FfiResult, &'static str> {
    let mut platforms = [std::ptr::null_mut::<c_void>(); 32];
    let mut num_platforms = 0u32;
    let status = unsafe { (api.get_platform_ids)(32, platforms.as_mut_ptr(), &mut num_platforms) };
    if status != CL_SUCCESS {
        return Err(match status {
            CL_PLATFORM_NOT_FOUND_KHR => "clGetPlatformIDs() failed: CL_PLATFORM_NOT_FOUND_KHR",
            CL_INVALID_VALUE => "clGetPlatformIDs() failed: CL_INVALID_VALUE",
            CL_OUT_OF_HOST_MEMORY => "clGetPlatformIDs() failed: CL_OUT_OF_HOST_MEMORY",
            _ => "clGetPlatformIDs() failed: unknown error",
        });
    }
    if num_platforms == 0 {
        return Err("clGetPlatformIDs returned 0 platforms");
    }

    let mut result = FfiResult {
        version: String::new(),
        name: String::new(),
        vendor: String::new(),
        gpus: Vec::new(),
    };
    let count = (num_platforms as usize).min(platforms.len());
    for &platform in &platforms[..count] {
        let raw_version = platform_string(api, platform, CL_PLATFORM_VERSION)
            .ok_or("clGetPlatformInfo() failed")?;
        if result.version.as_str() < raw_version.as_str() {
            let mut pretty = raw_version.as_str();
            if pretty.len() >= 7 && pretty[..7].eq_ignore_ascii_case("OpenCL ") {
                pretty = &pretty[7..];
            }
            result.version = pretty.trim_matches(' ').to_string();
            if let Some(name) = platform_string(api, platform, CL_PLATFORM_NAME) {
                result.name = name;
            }
            if let Some(vendor) = platform_string(api, platform, CL_PLATFORM_VENDOR) {
                result.vendor = vendor;
            }
        }

        let mut devices = [std::ptr::null_mut::<c_void>(); 32];
        let mut num_devices = 32u32;
        let status =
            unsafe { (api.get_device_ids)(platform, CL_DEVICE_TYPE_GPU, 32, devices.as_mut_ptr(), &mut num_devices) };
        if status != CL_SUCCESS {
            continue;
        }
        let device_count = (num_devices as usize).min(devices.len());
        for &device in &devices[..device_count] {
            let Some(name) = string_info(api.get_device_info, device, CL_DEVICE_NAME) else {
                continue;
            };
            let mut gpu = super::super::gpu::GpuResult {
                name,
                device_id: device as usize as u64,
                ..super::super::gpu::GpuResult::default()
            };
            gpu.platform_api = string_info(api.get_device_info, device, CL_DEVICE_VERSION)
                .map(|value| value.trim_end_matches(' ').to_string())
                .unwrap_or_else(|| "OpenCL".to_string());
            if let Some(vendor_id) = device_value::<u32>(api, device, CL_DEVICE_VENDOR_ID)
                && let Some(vendor) = super::super::gpu::vendor_string(vendor_id as u16)
            {
                gpu.vendor = vendor.to_string();
            }
            if gpu.vendor.is_empty()
                && let Some(vendor) = string_info(api.get_device_info, device, CL_DEVICE_VENDOR)
            {
                gpu.vendor = vendor;
            }
            if let Some(driver) = string_info(api.get_device_info, device, CL_DRIVER_VERSION) {
                gpu.driver = match driver.split_once(' ') {
                    Some((_, rest)) if !rest.is_empty() => rest.to_string(),
                    _ => driver,
                };
            }
            if let Some(units) = device_value::<u32>(api, device, CL_DEVICE_MAX_COMPUTE_UNITS) {
                gpu.core_count = Some(units as i32);
            }
            if let Some(freq) = device_value::<u32>(api, device, CL_DEVICE_MAX_CLOCK_FREQUENCY) {
                gpu.frequency = freq;
            }
            if let Some(unified) = device_value::<u32>(api, device, CL_DEVICE_HOST_UNIFIED_MEMORY) {
                gpu.gpu_type = if unified != 0 {
                    super::super::gpu::GPU_TYPE_INTEGRATED
                } else {
                    super::super::gpu::GPU_TYPE_DISCRETE
                };
                if let Some(size) = device_value::<u64>(api, device, CL_DEVICE_GLOBAL_MEM_SIZE) {
                    if gpu.gpu_type == super::super::gpu::GPU_TYPE_INTEGRATED {
                        gpu.shared_total = Some(size);
                    } else {
                        gpu.dedicated_total = Some(size);
                    }
                }
            }
            result.gpus.push(gpu);
        }
    }
    Ok(result)
}

pub(super) fn detect() -> Result<FfiResult, &'static str> {
    let Some(api) = Api::load() else {
        return Err("dlopen(libOpenCL.so) failed");
    };
    detect_inner(&api)
}
