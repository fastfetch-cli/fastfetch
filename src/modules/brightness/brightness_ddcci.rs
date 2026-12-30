#![allow(unsafe_code)]
//! Quarantined I2C/DDC-CI backend for `brightness`, ported from the native
//! Linux path in brightness_linux.c: bus candidate filtering, VCP 0x10
//! reads over I2C_RDWR, EDID monitor names and the i2c_cache.txt cache.

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::os::fd::AsRawFd as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[repr(C)]
struct I2cMsg {
    addr: u16,
    flags: u16,
    len: u16,
    buf: *mut u8,
}

#[repr(C)]
struct I2cRdwr {
    msgs: *mut I2cMsg,
    nmsgs: u32,
}

const _: () = assert!(std::mem::size_of::<I2cMsg>() == 16);
const _: () = assert!(std::mem::size_of::<I2cRdwr>() == 16);
const _: () = assert!(std::mem::offset_of!(I2cMsg, buf) == 8);
const _: () = assert!(std::mem::offset_of!(I2cRdwr, nmsgs) == 8);

const I2C_RDWR: u64 = 0x0707;
const I2C_M_RD: u16 = 0x0001;
const DDC_EDID_ADDR: u16 = 0x50;
const DDC_CI_ADDR: u16 = 0x37;
const DDC_CI_WRITE_ADDR: u8 = 0x6e;
const DDC_CI_VCP_COMMAND: u8 = 0x51;
const DDC_CI_GET_VCP: u8 = 0x01;
const DDC_CI_COMMAND_PACKET: u8 = 0x80;
const DDC_CI_LUMINANCE_OPCODE: u8 = 0x10;
const DDC_CI_VCP_RESPONSE_PACKET_SIZE: usize = 11;
const DDC_CI_RESPONSE_CHECKSUM_ADDR: u8 = 0x50;

pub(super) struct DdcDisplay {
    pub name: String,
    pub current: f64,
    pub max: f64,
    pub min: f64,
    pub builtin: bool,
}

fn checksum(address: u8, data: &[u8]) -> u8 {
    data.iter().fold(address, |value, byte| value ^ byte)
}

fn make_get_vcp_request() -> [u8; 5] {
    let mut request = [
        DDC_CI_VCP_COMMAND,
        DDC_CI_COMMAND_PACKET | 2,
        DDC_CI_GET_VCP,
        DDC_CI_LUMINANCE_OPCODE,
        0,
    ];
    request[4] = checksum(DDC_CI_WRITE_ADDR, &request[..4]);
    request
}

fn valid_response(response: &[u8; 12]) -> bool {
    response[0] == DDC_CI_WRITE_ADDR
        && response[1] == DDC_CI_COMMAND_PACKET | 8
        && response[2] == 0x02
        && response[3] == 0x00
        && response[4] == DDC_CI_LUMINANCE_OPCODE
        && response[5] == 0x00
        && checksum(DDC_CI_RESPONSE_CHECKSUM_ADDR, &response[..DDC_CI_VCP_RESPONSE_PACKET_SIZE - 1])
            == response[DDC_CI_VCP_RESPONSE_PACKET_SIZE - 1]
}

fn open_bus(bus: i32) -> Option<std::fs::File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_CLOEXEC)
        .open(format!("/dev/i2c-{bus}"))
        .ok()
}

fn read_ddc_response(fd: i32, sleep_ms: u32) -> Option<(u32, u32)> {
    let mut request = make_get_vcp_request();
    let mut message = I2cMsg {
        addr: DDC_CI_ADDR,
        flags: 0,
        len: request.len() as u16,
        buf: request.as_mut_ptr(),
    };
    let mut transfer = I2cRdwr { msgs: &mut message, nmsgs: 1 };
    // SAFETY: `transfer` points at the live `message` whose `buf` points at
    // the live 5-byte request; I2C_RDWR reads only those fields.
    let result = unsafe { libc::ioctl(fd, I2C_RDWR as _, &mut transfer) };
    if result != 1 {
        return None;
    }

    std::thread::sleep(Duration::from_millis(u64::from(sleep_ms)));

    let mut response = [0u8; 12];
    message.flags = I2C_M_RD;
    message.len = response.len() as u16;
    message.buf = response.as_mut_ptr();
    let mut transfer = I2cRdwr { msgs: &mut message, nmsgs: 1 };
    // SAFETY: same live message, now pointing at the 12-byte response.
    let result = unsafe { libc::ioctl(fd, I2C_RDWR as _, &mut transfer) };
    if result != 1 || !valid_response(&response) {
        return None;
    }
    let max = (u32::from(response[6]) << 8) | u32::from(response[7]);
    let current = (u32::from(response[8]) << 8) | u32::from(response[9]);
    Some((current, max))
}

fn read_edid(fd: i32) -> Option<[u8; 128]> {
    let mut offset = 0u8;
    let mut edid = [0u8; 128];
    let mut messages = [
        I2cMsg { addr: DDC_EDID_ADDR, flags: 0, len: 1, buf: &mut offset },
        I2cMsg {
            addr: DDC_EDID_ADDR,
            flags: I2C_M_RD,
            len: edid.len() as u16,
            buf: edid.as_mut_ptr(),
        },
    ];
    let mut transfer = I2cRdwr { msgs: messages.as_mut_ptr(), nmsgs: messages.len() as u32 };
    // SAFETY: both messages point at live buffers (offset and edid) and
    // `transfer` points at the live message array.
    let result = unsafe { libc::ioctl(fd, I2C_RDWR as _, &mut transfer) };
    (result == 2).then_some(edid)
}

fn read_trimmed(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|value| value.trim_end().to_string())
}

fn find_class_dir(path: &Path) -> Option<PathBuf> {
    let mut dir = std::fs::canonicalize(path).ok()?;
    loop {
        if dir.join("class").is_file() {
            return Some(dir);
        }
        if dir == Path::new("/") {
            return None;
        }
        let parent = dir.parent()?.to_path_buf();
        if parent == dir {
            return None;
        }
        dir = parent;
    }
}

fn find_adapter_dir(bus: i32) -> Option<PathBuf> {
    let candidates = [
        format!("/sys/bus/i2c/devices/i2c-{bus}"),
        format!("/sys/bus/i2c/devices/i2c-{bus}/device"),
        format!("/sys/bus/i2c/devices/i2c-{bus}/i2c-dev/i2c-{bus}/device"),
    ];
    candidates.iter().find_map(|path| find_class_dir(Path::new(path)))
}

fn is_nouveau_driver(adapter: &Path) -> bool {
    let resolved = std::fs::canonicalize(adapter.join("driver/module"))
        .or_else(|_| std::fs::canonicalize(adapter.join("driver")))
        .ok();
    resolved
        .and_then(|path| path.file_name().map(OsString::from))
        .is_some_and(|name| name == "nouveau")
}

fn read_adapter_class(adapter: &Path) -> Option<u32> {
    let content = std::fs::read_to_string(adapter.join("class")).ok()?;
    let trimmed = content.trim_start();
    let digits = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")).unwrap_or(trimmed);
    let end = digits.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    u32::from_str_radix(&digits[..end], 16).ok()
}

fn is_soc_system() -> bool {
    std::fs::read_dir("/sys/devices/platform").is_ok_and(|entries| {
        entries.flatten().any(|entry| entry.file_name().to_string_lossy().starts_with("soc"))
    })
}

fn is_i2c_bus_candidate(bus: i32) -> bool {
    let name_path = format!("/sys/bus/i2c/devices/i2c-{bus}/name");
    let name = read_trimmed(Path::new(&name_path));
    if let Some(name) = &name {
        if name == "DPMST" {
            return true;
        }
        for prefix in [
            "SMBus",
            "Synopsys DesignWare",
            "soc:i2cdsi",
            "smu",
            "mac-io",
            "u4",
            "AMDGPU SMU",
            "AMDGPU DM i2c OEM bus",
        ] {
            if name.starts_with(prefix) {
                return false;
            }
        }
    }

    let adapter = find_adapter_dir(bus);
    if name.is_some()
        && adapter.as_deref().is_some_and(is_nouveau_driver)
        && !name.as_deref().is_some_and(|value| value.starts_with("nvkm-"))
    {
        return false;
    }

    if let Some(class) = adapter.as_deref().and_then(read_adapter_class)
        && class != 0
    {
        let class_bits = class & 0x00ff_0000;
        return class_bits == 0x0003_0000 || class_bits == 0x000a_0000;
    }

    is_soc_system()
}

fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(base.join("fastfetch/brightness/i2c_cache.txt"))
}

fn load_cache() -> Vec<i32> {
    let Some(path) = cache_path() else {
        return Vec::new();
    };
    let Ok(content) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut tokens = content.split_whitespace();
    let Some(count) = tokens.next().and_then(|token| token.parse::<i64>().ok()) else {
        return Vec::new();
    };
    if !(1..=32).contains(&count) {
        return Vec::new();
    }
    let mut devices = Vec::new();
    for _ in 0..count {
        let Some(token) = tokens.next() else { return Vec::new(); };
        let Ok(device) = token.parse::<i64>() else { return Vec::new(); };
        if !(0..100).contains(&device) {
            return Vec::new();
        }
        devices.push(device as i32);
    }
    if tokens.next().is_some() {
        return Vec::new();
    }
    for &device in &devices {
        if !is_i2c_bus_candidate(device) || open_bus(device).is_none() {
            return Vec::new();
        }
    }
    devices
}

fn save_cache(devices: &[i32]) {
    if devices.is_empty() {
        return;
    }
    let Some(path) = cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut content = devices.len().to_string();
    for device in devices {
        content.push_str(&format!(" {device}"));
    }
    let _ = std::fs::write(path, content);
}

fn scan_i2c_devices(sleep_ms: u32) -> Option<Vec<i32>> {
    let mut devices = Vec::new();
    for bus in 0..100i32 {
        if devices.len() >= 32 {
            break;
        }
        if !is_i2c_bus_candidate(bus) {
            continue;
        }
        let Some(file) = open_bus(bus) else {
            continue;
        };
        if read_ddc_response(file.as_raw_fd(), sleep_ms).is_some() {
            devices.push(bus);
        }
    }
    (!devices.is_empty()).then_some(devices)
}

fn detect_cached_devices(
    sleep_ms: u32,
    devices: &mut Vec<i32>,
    result: &mut Vec<DdcDisplay>,
) -> bool {
    let before = result.len();
    let candidates = devices.clone();
    devices.clear();
    for device in candidates {
        if !is_i2c_bus_candidate(device) {
            continue;
        }
        let Some(file) = open_bus(device) else {
            continue;
        };
        let Some((current, max)) = read_ddc_response(file.as_raw_fd(), sleep_ms) else {
            continue;
        };
        if max == 0 || current > max {
            continue;
        }
        devices.push(device);
        let mut name = String::new();
        if let Some(edid) = read_edid(file.as_raw_fd()) {
            name = super::edid_name(&edid);
        }
        if name.is_empty() {
            name = format!("I2C-{device}");
        }
        result.push(DdcDisplay {
            name,
            current: f64::from(current),
            max: f64::from(max),
            min: 0.0,
            builtin: false,
        });
    }
    result.len() > before
}

pub(super) fn detect(sleep_ms: u32) -> Vec<DdcDisplay> {
    let mut result = Vec::new();
    let mut cache = load_cache();
    if cache.is_empty() {
        let Some(found) = scan_i2c_devices(sleep_ms) else {
            return result;
        };
        cache = found;
    }

    if !detect_cached_devices(sleep_ms, &mut cache, &mut result) {
        let Some(mut found) = scan_i2c_devices(sleep_ms) else {
            return result;
        };
        if !detect_cached_devices(sleep_ms, &mut found, &mut result) {
            return result;
        }
        cache = found;
    }
    save_cache(&cache);
    result
}
