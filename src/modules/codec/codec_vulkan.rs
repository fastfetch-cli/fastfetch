#![allow(unsafe_code)]
//! Quarantined Vulkan FFI for the `codec` module, ported from
//! detection/codec/codec_vulkan.c. dlopens libvulkan, enumerates physical
//! devices and their queue families, and reports the video codec operations
//! advertised through VK_KHR_video_queue/decode/encode.

use std::ffi::{CString, c_char, c_void};

type VkResult = i32;
type VkGetInstanceProcAddrFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
type VkCreateInstanceFn =
    unsafe extern "C" fn(*const VkInstanceCreateInfo, *const c_void, *mut *mut c_void) -> VkResult;
type VkDestroyInstanceFn = unsafe extern "C" fn(*mut c_void, *const c_void);
type VkEnumeratePhysicalDevicesFn = unsafe extern "C" fn(*mut c_void, *mut u32, *mut *mut c_void) -> VkResult;
type VkEnumerateDeviceExtensionPropertiesFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, *mut u32, *mut VkExtensionProperties) -> VkResult;
type VkGetPhysicalDevicePropertiesFn = unsafe extern "C" fn(*mut c_void, *mut PhysicalDevicePropertiesBuf);
type VkGetPhysicalDeviceQueueFamilyProperties2Fn =
    unsafe extern "C" fn(*mut c_void, *mut u32, *mut VkQueueFamilyProperties2);
type VkEnumerateInstanceVersionFn = unsafe extern "C" fn(*mut u32) -> VkResult;

const VK_SUCCESS: VkResult = 0;
const VK_ERROR_OUT_OF_HOST_MEMORY: VkResult = -1;
const VK_ERROR_INITIALIZATION_FAILED: VkResult = -3;
const VK_STRUCTURE_TYPE_QUEUE_FAMILY_PROPERTIES_2: i32 = 1_000_059_005;
const VK_STRUCTURE_TYPE_QUEUE_FAMILY_VIDEO_PROPERTIES_KHR: i32 = 1_000_023_012;
const VK_QUEUE_VIDEO_DECODE_BIT_KHR: u32 = 0x20;
const VK_QUEUE_VIDEO_ENCODE_BIT_KHR: u32 = 0x40;

const H264: u32 = 1 << 7;
const HEVC: u32 = 1 << 12;
const VP9: u32 = 1 << 13;
const AV1: u32 = 1 << 14;

#[repr(C)]
struct VkApplicationInfo {
    s_type: i32,
    p_next: *const c_void,
    p_application_name: *const c_char,
    application_version: u32,
    p_engine_name: *const c_char,
    engine_version: u32,
    api_version: u32,
}

#[repr(C)]
struct VkInstanceCreateInfo {
    s_type: i32,
    p_next: *const c_void,
    flags: u32,
    p_application_info: *const VkApplicationInfo,
    enabled_layer_count: u32,
    pp_enabled_layer_names: *const *const c_char,
    enabled_extension_count: u32,
    pp_enabled_extension_names: *const *const c_char,
}

#[repr(C, align(8))]
struct PhysicalDevicePropertiesBuf([u8; 1024]);

impl Default for PhysicalDevicePropertiesBuf {
    fn default() -> Self {
        Self([0; 1024])
    }
}

impl PhysicalDevicePropertiesBuf {
    fn device_name(&self) -> String {
        let raw = &self.0[20..20 + 256];
        let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
        String::from_utf8_lossy(&raw[..end]).into_owned()
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkExtensionProperties {
    extension_name: [u8; 256],
    spec_version: u32,
}

impl Default for VkExtensionProperties {
    fn default() -> Self {
        Self { extension_name: [0; 256], spec_version: 0 }
    }
}

impl VkExtensionProperties {
    fn name(&self) -> &[u8] {
        let end = self.extension_name.iter().position(|b| *b == 0).unwrap_or(256);
        &self.extension_name[..end]
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VkExtent3D {
    width: u32,
    height: u32,
    depth: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VkQueueFamilyProperties {
    queue_flags: u32,
    queue_count: u32,
    timestamp_valid_bits: u32,
    min_image_transfer_granularity: VkExtent3D,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkQueueFamilyProperties2 {
    s_type: i32,
    p_next: *mut c_void,
    queue_family_properties: VkQueueFamilyProperties,
}

impl Default for VkQueueFamilyProperties2 {
    fn default() -> Self {
        Self {
            s_type: 0,
            p_next: std::ptr::null_mut(),
            queue_family_properties: VkQueueFamilyProperties::default(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkQueueFamilyVideoPropertiesKHR {
    s_type: i32,
    p_next: *mut c_void,
    video_codec_operations: u32,
}

impl Default for VkQueueFamilyVideoPropertiesKHR {
    fn default() -> Self {
        Self { s_type: 0, p_next: std::ptr::null_mut(), video_codec_operations: 0 }
    }
}

pub(super) struct VulkanResult {
    pub gpu: String,
    pub decoders: u32,
    pub encoders: u32,
    pub platform_api: &'static str,
}

fn lib() -> *mut c_void {
    for name in ["libvulkan.so.1", "libvulkan.so.2", "libvulkan.so"] {
        if let Ok(cname) = CString::new(name) {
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

fn fntype<T>(ptr: *mut c_void) -> Option<T> {
    if ptr.is_null() || std::mem::size_of::<T>() != std::mem::size_of::<*mut c_void>() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&ptr) })
}

fn project_version() -> u32 {
    let mut parts = env!("CARGO_PKG_VERSION").split('.');
    let major: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(2);
    let minor: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let patch: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (major << 22) | (minor << 12) | patch
}

fn create_instance_error(res: VkResult) -> &'static str {
    match res {
        VK_ERROR_OUT_OF_HOST_MEMORY => "ffvkCreateInstance() failed: VK_ERROR_OUT_OF_HOST_MEMORY",
        -2 => "ffvkCreateInstance() failed: VK_ERROR_OUT_OF_DEVICE_MEMORY",
        VK_ERROR_INITIALIZATION_FAILED => "ffvkCreateInstance() failed: VK_ERROR_INITIALIZATION_FAILED",
        -6 => "ffvkCreateInstance() failed: VK_ERROR_LAYER_NOT_PRESENT",
        -7 => "ffvkCreateInstance() failed: VK_ERROR_EXTENSION_NOT_PRESENT",
        -9 => "ffvkCreateInstance() failed: VK_ERROR_INCOMPATIBLE_DRIVER",
        _ => "ffvkCreateInstance() failed: unknown error",
    }
}

pub(super) fn detect(show_encoder: bool, show_decoder: bool) -> Result<Vec<VulkanResult>, &'static str> {
    let handle = lib();
    if handle.is_null() {
        return Err("dlopen(libvulkan.so) failed");
    }
    let result = detect_with_lib(handle, show_encoder, show_decoder);
    unsafe { libc::dlclose(handle) };
    result
}

fn detect_with_lib(
    handle: *mut c_void,
    show_encoder: bool,
    show_decoder: bool,
) -> Result<Vec<VulkanResult>, &'static str> {
    let get_instance_proc = fntype::<VkGetInstanceProcAddrFn>(sym(handle, "vkGetInstanceProcAddr"))
        .ok_or("dlsym vkGetInstanceProcAddr failed")?;
    let create_instance = fntype::<VkCreateInstanceFn>(sym(handle, "vkCreateInstance"))
        .ok_or("dlsym vkCreateInstance failed")?;
    let destroy_instance = fntype::<VkDestroyInstanceFn>(sym(handle, "vkDestroyInstance"))
        .ok_or("dlsym vkDestroyInstance failed")?;
    let enumerate_devices = fntype::<VkEnumeratePhysicalDevicesFn>(sym(handle, "vkEnumeratePhysicalDevices"))
        .ok_or("dlsym vkEnumeratePhysicalDevices failed")?;
    let enumerate_extensions =
        fntype::<VkEnumerateDeviceExtensionPropertiesFn>(sym(handle, "vkEnumerateDeviceExtensionProperties"))
            .ok_or("dlsym vkEnumerateDeviceExtensionProperties failed")?;

    let mut api_version = 1u32 << 22;
    if let Some(enumerate_version) = fntype::<VkEnumerateInstanceVersionFn>(unsafe {
        get_instance_proc(std::ptr::null_mut(), c"vkEnumerateInstanceVersion".as_ptr())
    }) {
        let mut detected = 0u32;
        if unsafe { enumerate_version(&mut detected) } == VK_SUCCESS {
            api_version = detected;
        }
    }

    let app_name = c"fastfetch";
    let engine_name = c"fastfetch-codec-vulkan";
    let version = project_version();
    let app_info = VkApplicationInfo {
        s_type: 0,
        p_next: std::ptr::null(),
        p_application_name: app_name.as_ptr(),
        application_version: version,
        p_engine_name: engine_name.as_ptr(),
        engine_version: version,
        api_version,
    };
    let create_info = VkInstanceCreateInfo {
        s_type: 1,
        p_next: std::ptr::null(),
        flags: 0,
        p_application_info: &app_info,
        enabled_layer_count: 0,
        pp_enabled_layer_names: std::ptr::null(),
        enabled_extension_count: 0,
        pp_enabled_extension_names: std::ptr::null(),
    };
    let mut instance: *mut c_void = std::ptr::null_mut();
    let res = unsafe { create_instance(&create_info, std::ptr::null(), &mut instance) };
    if res != VK_SUCCESS {
        return Err(create_instance_error(res));
    }

    let result = (|| -> Result<Vec<VulkanResult>, &'static str> {
        let get_properties = fntype::<VkGetPhysicalDevicePropertiesFn>(unsafe {
            get_instance_proc(instance, c"vkGetPhysicalDeviceProperties".as_ptr())
        })
        .ok_or("vkGetPhysicalDeviceProperties is not available")?;
        let get_queue_families = fntype::<VkGetPhysicalDeviceQueueFamilyProperties2Fn>(unsafe {
            get_instance_proc(instance, c"vkGetPhysicalDeviceQueueFamilyProperties2".as_ptr())
        })
        .ok_or("vkGetPhysicalDeviceQueueFamilyProperties2 is not available")?;

        let mut device_count = 0u32;
        let res = unsafe { enumerate_devices(instance, &mut device_count, std::ptr::null_mut()) };
        if res != VK_SUCCESS {
            return Err("ffvkEnumeratePhysicalDevices() failed during Vulkan codec detection");
        }
        if device_count == 0 {
            return Err("No Vulkan physical devices found");
        }
        let mut devices = vec![std::ptr::null_mut::<c_void>(); device_count as usize];
        let res = unsafe { enumerate_devices(instance, &mut device_count, devices.as_mut_ptr()) };
        if res != VK_SUCCESS {
            return Err("ffvkEnumeratePhysicalDevices() failed during Vulkan codec detection");
        }
        devices.truncate(device_count as usize);

        let mut results = Vec::new();
        let mut saw_video_queue_extension = false;
        for &device in &devices {
            let mut properties = PhysicalDevicePropertiesBuf::default();
            unsafe { get_properties(device, &mut properties) };

            let mut extension_count = 0u32;
            let res = unsafe {
                enumerate_extensions(device, std::ptr::null(), &mut extension_count, std::ptr::null_mut())
            };
            if res != VK_SUCCESS || extension_count == 0 {
                continue;
            }
            let mut extensions = vec![VkExtensionProperties::default(); extension_count as usize];
            let res = unsafe {
                enumerate_extensions(device, std::ptr::null(), &mut extension_count, extensions.as_mut_ptr())
            };
            if res != VK_SUCCESS {
                continue;
            }
            extensions.truncate(extension_count as usize);
            let has_extension = |name: &[u8]| extensions.iter().any(|ext| ext.name() == name);
            let has_video_decode =
                show_decoder && has_extension(b"VK_KHR_video_decode_queue");
            let has_video_encode =
                show_encoder && has_extension(b"VK_KHR_video_encode_queue");
            if !has_video_decode && !has_video_encode {
                continue;
            }
            saw_video_queue_extension = true;

            let mut queue_count = 0u32;
            unsafe { get_queue_families(device, &mut queue_count, std::ptr::null_mut()) };
            if queue_count == 0 {
                continue;
            }
            let mut queue_props = vec![VkQueueFamilyProperties2::default(); queue_count as usize];
            let mut video_props = vec![VkQueueFamilyVideoPropertiesKHR::default(); queue_count as usize];
            for i in 0..queue_count as usize {
                video_props[i].s_type = VK_STRUCTURE_TYPE_QUEUE_FAMILY_VIDEO_PROPERTIES_KHR;
                queue_props[i].s_type = VK_STRUCTURE_TYPE_QUEUE_FAMILY_PROPERTIES_2;
                queue_props[i].p_next = &mut video_props[i] as *mut _ as *mut c_void;
            }
            unsafe { get_queue_families(device, &mut queue_count, queue_props.as_mut_ptr()) };
            queue_props.truncate(queue_count as usize);
            video_props.truncate(queue_count as usize);

            let mut decoders = 0u32;
            let mut encoders = 0u32;
            for (family, video) in queue_props.iter().zip(video_props.iter()) {
                let flags = family.queue_family_properties.queue_flags;
                let operations = video.video_codec_operations;
                if has_video_decode && flags & VK_QUEUE_VIDEO_DECODE_BIT_KHR != 0 {
                    if operations & 0x1 != 0 { decoders |= H264; }
                    if operations & 0x2 != 0 { decoders |= HEVC; }
                    if operations & 0x4 != 0 { decoders |= AV1; }
                    if operations & 0x8 != 0 { decoders |= VP9; }
                }
                if has_video_encode && flags & VK_QUEUE_VIDEO_ENCODE_BIT_KHR != 0 {
                    if operations & 0x1_0000 != 0 { encoders |= H264; }
                    if operations & 0x2_0000 != 0 { encoders |= HEVC; }
                    if operations & 0x4_0000 != 0 { encoders |= AV1; }
                }
            }
            if decoders == 0 && encoders == 0 {
                continue;
            }
            results.push(VulkanResult {
                gpu: properties.device_name(),
                decoders,
                encoders,
                platform_api: "Vulkan Video",
            });
        }
        if !results.is_empty() {
            Ok(results)
        } else if saw_video_queue_extension {
            Err("No supported Vulkan video codec operations found")
        } else {
            Err("VK_KHR_video_queue is not supported by any Vulkan physical device")
        }
    })();

    unsafe { destroy_instance(instance, std::ptr::null()) };
    result
}
