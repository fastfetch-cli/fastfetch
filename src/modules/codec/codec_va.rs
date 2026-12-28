#![allow(unsafe_code)]
//! Quarantined FFI for the `codec` module: the loader and VA-API calls
//! ported directly from codec_linux.c. Everything here is Linux-only and
//! mirrors upstream's dlopen("libva.so.2") / dlopen("libva-drm.so.2")
//! probing of every /dev/dri/renderD node.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

type VaGetDisplayDrmFn = unsafe extern "C" fn(c_int) -> *mut c_void;
type VaInitializeFn = unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_int;
type VaTerminateFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type VaMaxNumFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type VaQueryConfigProfilesFn =
    unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_int;
type VaQueryConfigEntrypointsFn =
    unsafe extern "C" fn(*mut c_void, c_int, *mut c_int, *mut c_int) -> c_int;
type VaQueryVendorStringFn = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type VaGetConfigAttributesFn =
    unsafe extern "C" fn(*mut c_void, c_int, c_int, *mut VaConfigAttrib, c_int) -> c_int;

/// `struct VAConfigAttrib`: `{ VAConfigAttribType type; unsigned int value; }`.
#[repr(C)]
struct VaConfigAttrib {
    type_: c_int,
    value: u32,
}

const VA_STATUS_SUCCESS: c_int = 0;
const VA_ATTRIB_NOT_SUPPORTED: u32 = 0x8000_0000;
const VA_CONFIG_ATTRIB_RT_FORMAT: c_int = 0;

const H263: u32 = 1 << 2;
const MJPEG: u32 = 1 << 3;
const MPEG2: u32 = 1 << 5;
const DIVX_XVID: u32 = 1 << 6;
const H264: u32 = 1 << 7;
const VC1: u32 = 1 << 10;
const VP8: u32 = 1 << 11;
const HEVC: u32 = 1 << 12;
const VP9: u32 = 1 << 13;
const AV1: u32 = 1 << 14;
const VVC: u32 = 1 << 15;

const EP_DECODER: c_int = 1;
const EP_ENCODER: c_int = 2;

pub(super) struct VaResult {
    pub gpu: String,
    pub decoders: u32,
    pub encoders: u32,
    pub platform_api: &'static str,
}

fn lib(names: &[&str]) -> *mut c_void {
    for name in names {
        if let Ok(cname) = CString::new(*name) {
            let handle = unsafe { libc::dlopen(cname.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            if !handle.is_null() {
                return handle;
            }
        }
    }
    std::ptr::null_mut()
}

fn sym(handle: *mut c_void, name: &str) -> *mut c_void {
    match CString::new(name) {
        Ok(name) => unsafe { libc::dlsym(handle, name.as_ptr()) },
        Err(_) => std::ptr::null_mut(),
    }
}

/// Interprets a dlsym'd pointer as the expected extern function type.
fn fntype<T>(ptr: *mut c_void) -> Option<T> {
    if ptr.is_null() || std::mem::size_of::<T>() != std::mem::size_of::<*mut c_void>() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&ptr) })
}

struct VaApi {
    va_handle: *mut c_void,
    drm_handle: *mut c_void,
    get_display_drm: VaGetDisplayDrmFn,
    initialize: VaInitializeFn,
    terminate: VaTerminateFn,
    max_num_profiles: VaMaxNumFn,
    max_num_entrypoints: VaMaxNumFn,
    query_config_profiles: VaQueryConfigProfilesFn,
    query_config_entrypoints: VaQueryConfigEntrypointsFn,
    query_vendor_string: VaQueryVendorStringFn,
    get_config_attributes: VaGetConfigAttributesFn,
}

impl Drop for VaApi {
    fn drop(&mut self) {
        unsafe {
            if !self.drm_handle.is_null() {
                libc::dlclose(self.drm_handle);
            }
            if !self.va_handle.is_null() {
                libc::dlclose(self.va_handle);
            }
        }
    }
}

impl VaApi {
    fn load() -> Result<Self, &'static str> {
        let va_handle = lib(&["libva.so.2", "libva.so"]);
        if va_handle.is_null() {
            return Err("dlopen(libva.so) failed");
        }
        let drm_handle = lib(&["libva-drm.so.2", "libva-drm.so"]);
        if drm_handle.is_null() {
            unsafe { libc::dlclose(va_handle) };
            return Err("dlopen(libva-drm.so) failed");
        }
        macro_rules! symbol {
            ($handle:expr, $name:literal) => {
                match fntype(sym($handle, $name)) {
                    Some(function) => function,
                    None => {
                        unsafe {
                            libc::dlclose(drm_handle);
                            libc::dlclose(va_handle);
                        }
                        return Err(concat!("dlsym ", $name, " failed"));
                    },
                }
            };
        }
        Ok(Self {
            va_handle,
            drm_handle,
            get_display_drm: symbol!(drm_handle, "vaGetDisplayDRM"),
            initialize: symbol!(va_handle, "vaInitialize"),
            terminate: symbol!(va_handle, "vaTerminate"),
            max_num_profiles: symbol!(va_handle, "vaMaxNumProfiles"),
            max_num_entrypoints: symbol!(va_handle, "vaMaxNumEntrypoints"),
            query_config_profiles: symbol!(va_handle, "vaQueryConfigProfiles"),
            query_config_entrypoints: symbol!(va_handle, "vaQueryConfigEntrypoints"),
            query_vendor_string: symbol!(va_handle, "vaQueryVendorString"),
            get_config_attributes: symbol!(va_handle, "vaGetConfigAttributes"),
        })
    }
}

/// vaProfileToType: the numeric VAProfile table from codec_linux.c.
fn profile_to_type(profile: c_int) -> u32 {
    match profile {
        11 => H263,
        12 => MJPEG,
        0 | 1 => MPEG2,
        2..=4 => DIVX_XVID,
        5 | 6 | 7 | 13 | 15 | 16 | 36 | 40 => H264,
        8..=10 => VC1,
        14 => VP8,
        17 | 18 | 23 | 24 | 25 | 26 | 27 | 28 | 29 | 30 | 31 | 34 => HEVC,
        19..=22 => VP9,
        32 | 33 | 39 => AV1,
        37 | 38 => VVC,
        _ => 0,
    }
}

/// vaGetEntrypointType.
fn entrypoint_show_type(entrypoint: c_int) -> c_int {
    match entrypoint {
        1 | 3 | 4 => EP_DECODER,
        6 | 8 | 11 => EP_ENCODER,
        _ => 0,
    }
}

fn profile_has_output(
    api: &VaApi,
    display: *mut c_void,
    max_entrypoints: c_int,
    entrypoints: &mut [c_int],
    profile: c_int,
    entrypoint_type: c_int,
) -> bool {
    let mut num_entrypoints = max_entrypoints;
    let status = unsafe {
        (api.query_config_entrypoints)(
            display,
            profile,
            entrypoints.as_mut_ptr(),
            &mut num_entrypoints,
        )
    };
    if status != VA_STATUS_SUCCESS || num_entrypoints <= 0 {
        return false;
    }
    let count = (num_entrypoints as usize).min(entrypoints.len());
    for &entrypoint in &entrypoints[..count] {
        if entrypoint_show_type(entrypoint) != entrypoint_type {
            continue;
        }
        let mut attrib = VaConfigAttrib { type_: VA_CONFIG_ATTRIB_RT_FORMAT, value: 0 };
        let status = unsafe {
            (api.get_config_attributes)(display, profile, entrypoint, &mut attrib, 1)
        };
        if status == VA_STATUS_SUCCESS
            && attrib.value != VA_ATTRIB_NOT_SUPPORTED
            && attrib.value != 0
        {
            return true;
        }
    }
    false
}

/// vaDetectDisplay: fill one result when at least one codec bit is found.
fn detect_display(
    api: &VaApi,
    display: *mut c_void,
    show_encoder: bool,
    show_decoder: bool,
    results: &mut Vec<VaResult>,
) -> bool {
    let mut major = 0;
    let mut minor = 0;
    if unsafe { (api.initialize)(display, &mut major, &mut minor) } != VA_STATUS_SUCCESS {
        unsafe { (api.terminate)(display) };
        return false;
    }
    let max_profiles = unsafe { (api.max_num_profiles)(display) };
    let max_entrypoints = unsafe { (api.max_num_entrypoints)(display) };
    if max_profiles <= 0 || max_entrypoints <= 0 {
        unsafe { (api.terminate)(display) };
        return false;
    }
    let mut profiles = vec![0; max_profiles as usize];
    let mut num_profiles = max_profiles;
    let status = unsafe {
        (api.query_config_profiles)(display, profiles.as_mut_ptr(), &mut num_profiles)
    };
    if status != VA_STATUS_SUCCESS {
        unsafe { (api.terminate)(display) };
        return false;
    }
    let mut entrypoints = vec![0; max_entrypoints as usize];
    let mut decoder_types = 0u32;
    let mut encoder_types = 0u32;
    let count = num_profiles.max(0) as usize;
    for &profile in &profiles[..count.min(profiles.len())] {
        let type_ = profile_to_type(profile);
        let has_decoder = show_decoder
            && decoder_types & type_ == 0
            && profile_has_output(
                api,
                display,
                max_entrypoints,
                &mut entrypoints,
                profile,
                EP_DECODER,
            );
        let has_encoder = show_encoder
            && encoder_types & type_ == 0
            && profile_has_output(
                api,
                display,
                max_entrypoints,
                &mut entrypoints,
                profile,
                EP_ENCODER,
            );
        if !has_decoder && !has_encoder {
            continue;
        }
        if has_decoder && type_ != 0 {
            decoder_types |= type_;
        }
        if has_encoder && type_ != 0 {
            encoder_types |= type_;
        }
    }
    if decoder_types != 0 || encoder_types != 0 {
        let vendor = unsafe { (api.query_vendor_string)(display) };
        let gpu = if vendor.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(vendor) }.to_string_lossy().into_owned()
        };
        results.push(VaResult {
            gpu,
            decoders: decoder_types,
            encoders: encoder_types,
            platform_api: "VA-API (DRM)",
        });
    }
    unsafe { (api.terminate)(display) };
    true
}

pub(super) fn detect(
    show_encoder: bool,
    show_decoder: bool,
) -> Result<Vec<VaResult>, &'static str> {
    let Ok(entries) = std::fs::read_dir("/dev/dri") else {
        return Err("opendir(/dev/dri/) failed");
    };
    let mut nodes: Vec<std::path::PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
        .map(|entry| entry.path())
        .collect();
    nodes.sort();

    let api = VaApi::load()?;
    let mut results = Vec::new();
    let mut initialized = false;
    for node in nodes {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_CLOEXEC)
            .open(&node);
        let Ok(file) = file else {
            continue;
        };
        let display = unsafe { (api.get_display_drm)(file.as_raw_fd()) };
        if display.is_null() {
            continue;
        }
        if detect_display(&api, display, show_encoder, show_decoder, &mut results) {
            initialized = true;
        }
    }
    if initialized {
        Ok(results)
    } else {
        Err("No DRM device could initialize VA-API")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn maps_upstream_profile_and_entrypoint_tables() {
        assert_eq!(super::profile_to_type(0), super::MPEG2);
        assert_eq!(super::profile_to_type(5), super::H264);
        assert_eq!(super::profile_to_type(11), super::H263);
        assert_eq!(super::profile_to_type(12), super::MJPEG);
        assert_eq!(super::profile_to_type(19), super::VP9);
        assert_eq!(super::profile_to_type(33), super::AV1);
        assert_eq!(super::profile_to_type(37), super::VVC);
        assert_eq!(super::profile_to_type(99), 0);
        assert_eq!(super::entrypoint_show_type(1), super::EP_DECODER);
        assert_eq!(super::entrypoint_show_type(6), super::EP_ENCODER);
        assert_eq!(super::entrypoint_show_type(10), 0);
    }
}
