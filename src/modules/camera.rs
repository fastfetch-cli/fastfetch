//! `camera` module: video capture devices, ported from camera_linux.c.
//! The quarantined camera_v4l2 submodule queries /dev/video0..9 through
//! V4L2 ioctls, matching upstream's capability filter, card/bus strings
//! and current capture format.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
};

#[cfg(target_os = "linux")]
mod camera_v4l2;

pub struct CameraDevice {
    pub name: String,
    pub id: String,
    pub colorspace: String,
    pub width: u32,
    pub height: u32,
}

fn detect() -> Result<Vec<CameraDevice>, &'static str> {
    #[cfg(target_os = "linux")]
    {
        camera_v4l2::detect()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(Vec::new())
    }
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let cameras = match detect() {
        Ok(cameras) => cameras,
        Err(error) => return vec![Row::error(instance.display_name("camera"), error)],
    };
    if cameras.is_empty() {
        return vec![Row::error(instance.display_name("camera"), "No camera found")];
    }

    cameras
        .iter()
        .enumerate()
        .map(|(index, dev)| {
            let index = if cameras.len() == 1 { 0 } else { index + 1 };
            let key = if index == 0 {
                instance.display_name("camera").to_string()
            } else {
                format!("{} {index}", instance.display_name("camera"))
            };
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let width = dev.width;
                let height = dev.height;
                let args = [
                    crate::format_args::FormatArg {
                        name: "name",
                        value: crate::format_args::ArgValue::Str(&dev.name),
                    },
                    crate::format_args::FormatArg {
                        name: "vendor",
                        value: crate::format_args::ArgValue::Str(""),
                    },
                    crate::format_args::FormatArg {
                        name: "colorspace",
                        value: crate::format_args::ArgValue::Str(&dev.colorspace),
                    },
                    crate::format_args::FormatArg {
                        name: "id",
                        value: crate::format_args::ArgValue::Str(&dev.id),
                    },
                    crate::format_args::FormatArg {
                        name: "width",
                        value: crate::format_args::ArgValue::UInt(width),
                    },
                    crate::format_args::FormatArg {
                        name: "height",
                        value: crate::format_args::ArgValue::UInt(height),
                    },
                ];
                let rendered = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return Row::new(&key, rendered).with_index(index as u32);
            }
            let mut value = dev.name.clone();
            if !dev.colorspace.is_empty() {
                value.push_str(&format!(" - {}", dev.colorspace));
            }
            if dev.width > 0 && dev.height > 0 {
                value.push_str(&format!(" ({}x{} px)", dev.width, dev.height));
            }
            Row::new(&key, value).with_index(index as u32)
        })
        .collect()
}

/// ffGenerateCameraJsonResult: vendor is never filled on Linux detection.
pub fn json(_instance: &Instance) -> JsonOutcome {
    let cameras = match detect() {
        Ok(cameras) => cameras,
        Err(error) => return JsonOutcome::Error(error.to_string()),
    };
    let mut arr = Json::Array(Vec::new());
    for dev in &cameras {
        let mut obj = Json::obj();
        obj.push("name", dev.name.clone());
        obj.push("vendor", "");
        obj.push("colorSpace", dev.colorspace.clone());
        obj.push("id", dev.id.clone());
        obj.push("width", dev.width as u64);
        obj.push("height", dev.height as u64);
        arr.push_value(obj);
    }
    JsonOutcome::Result(arr)
}
