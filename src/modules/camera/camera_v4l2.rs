#![allow(unsafe_code)]
//! Quarantined V4L2 ioctl path for `camera`, ported from camera_linux.c.
//! The capability and format structs mirror <linux/videodev2.h> layouts;
//! compile-time assertions below pin their sizes and offsets.

use std::os::fd::AsRawFd as _;
use std::os::unix::fs::OpenOptionsExt as _;

#[repr(C)]
struct Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

#[repr(C)]
struct PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    priv_: u32,
    flags: u32,
    ycbcr_enc: u32,
    quantization: u32,
    xfer_func: u32,
}

#[repr(C)]
struct Format {
    kind: u32,
    _padding: u32,
    pix: PixFormat,
    _rest: [u8; 152],
}

const _: () = assert!(std::mem::size_of::<Capability>() == 104);
const _: () = assert!(std::mem::size_of::<Format>() == 208);
const _: () = assert!(std::mem::offset_of!(Capability, card) == 16);
const _: () = assert!(std::mem::offset_of!(Capability, bus_info) == 48);
const _: () = assert!(std::mem::offset_of!(Capability, capabilities) == 84);
const _: () = assert!(std::mem::offset_of!(Format, pix) == 8);

const VIDIOC_QUERYCAP: u64 = 0x8068_5600;
const VIDIOC_G_FMT: u64 = 0xc0d0_5604;
const V4L2_BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const V4L2_CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;

fn c_array(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn colorspace_name(colorspace: u32) -> &'static str {
    match colorspace {
        1 => "SMPTE 170M",
        2 => "SMPTE 240M",
        4 => "BT.878",
        5 => "NTSC",
        6 => "EBU 3213",
        7 => "JPEG",
        3 | 8 => "sRGB",
        9 => "Adobe RGB",
        10 => "BT.2020",
        11 => "RAW",
        12 => "DCI-P3",
        _ => "",
    }
}

pub(super) fn detect() -> Result<Vec<super::CameraDevice>, &'static str> {
    let mut result = Vec::new();
    for index in 0..=9u8 {
        let path = format!("/dev/video{index}");
        let file = match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_CLOEXEC)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) => {
                if error.raw_os_error() == Some(libc::ENOENT) {
                    break;
                }
                if error.raw_os_error() == Some(libc::ENXIO) {
                    continue;
                }
                return Err("Failed to open /dev/videoN");
            },
        };

        let mut cap = Capability {
            driver: [0; 16],
            card: [0; 32],
            bus_info: [0; 32],
            version: 0,
            capabilities: 0,
            device_caps: 0,
            reserved: [0; 3],
        };
        // SAFETY: `cap` is a live, properly aligned v4l2_capability layout
        // pinned by the compile-time size/offset assertions above.
        let status = unsafe {
            libc::ioctl(file.as_raw_fd(), VIDIOC_QUERYCAP as _, &mut cap as *mut Capability)
        };
        if status < 0 || cap.capabilities & V4L2_CAP_VIDEO_CAPTURE == 0 {
            continue;
        }

        let mut format = Format {
            kind: V4L2_BUF_TYPE_VIDEO_CAPTURE,
            _padding: 0,
            pix: PixFormat {
                width: 0,
                height: 0,
                pixelformat: 0,
                field: 0,
                bytesperline: 0,
                sizeimage: 0,
                colorspace: 0,
                priv_: 0,
                flags: 0,
                ycbcr_enc: 0,
                quantization: 0,
                xfer_func: 0,
            },
            _rest: [0; 152],
        };
        // SAFETY: `format` is a live, properly aligned v4l2_format layout
        // pinned by the compile-time size/offset assertions above.
        let status =
            unsafe { libc::ioctl(file.as_raw_fd(), VIDIOC_G_FMT as _, &mut format as *mut Format) };
        if status < 0 {
            continue;
        }

        result.push(super::CameraDevice {
            name: c_array(&cap.card),
            id: c_array(&cap.bus_info),
            colorspace: colorspace_name(format.pix.colorspace).to_string(),
            width: format.pix.width,
            height: format.pix.height,
        });
    }
    Ok(result)
}
