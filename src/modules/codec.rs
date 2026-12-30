//! `codec` module: hardware video acceleration capabilities, ported from
//! codec_linux.c. The quarantined codec_va submodule dlopens
//! libva/libva-drm and interrogates each /dev/dri/renderD node directly,
//! including the RT format attribute check. The VDPAU fallback needs a
//! live X11 display and is not ported.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
};

#[cfg(target_os = "linux")]
mod codec_va;
#[cfg(target_os = "linux")]
mod codec_vulkan;

/// The FFCodecType bitfield, in print order.
#[derive(Clone, Copy, PartialEq, Eq)]
struct CodecType(u32);

const H263: CodecType = CodecType(1 << 2);
const MJPEG: CodecType = CodecType(1 << 3);
const MPEG2: CodecType = CodecType(1 << 5);
const DIVX_XVID: CodecType = CodecType(1 << 6);
const H264: CodecType = CodecType(1 << 7);
const VC1: CodecType = CodecType(1 << 10);
const VP8: CodecType = CodecType(1 << 11);
const HEVC: CodecType = CodecType(1 << 12);
const VP9: CodecType = CodecType(1 << 13);
const AV1: CodecType = CodecType(1 << 14);
const VVC: CodecType = CodecType(1 << 15);

/// Every type bit VA-API can produce, in ffCodecTypeToString print order.
const VA_TYPES: [CodecType; 11] = [
    H263, MJPEG, MPEG2, DIVX_XVID, H264, VC1, VP8, HEVC, VP9, AV1, VVC,
];

/// ffCodecTypeToString.
fn codec_type_name(type_: CodecType) -> &'static str {
    match type_ {
        H263 => "H.263",
        MJPEG => "MJPEG",
        MPEG2 => "MPEG-2",
        DIVX_XVID => "DivX / Xvid",
        H264 => "H.264",
        VC1 => "VC-1",
        VP8 => "VP8",
        HEVC => "HEVC / H.265",
        VP9 => "VP9",
        AV1 => "AV1",
        VVC => "VVC / H.266",
        _ => "Unknown",
    }
}

struct CodecResult {
    gpu: String,
    decoders: CodecType,
    encoders: CodecType,
    /// The detection backend that produced the entry.
    platform_api: &'static str,
}

const CODEC_API_AUTO: u8 = 0;
const CODEC_API_VA_API: u8 = 1;
const CODEC_API_VDPAU: u8 = 2;
const CODEC_API_VULKAN: u8 = 7;

/// ffDetectCodec: Vulkan dispatch, else VA-API (explicit or auto), else
/// the unsupported VDPAU fallback.
fn detect(options: &CodecOptions) -> Result<Vec<CodecResult>, &'static str> {
    #[cfg(target_os = "linux")]
    {
        if options.api == CODEC_API_VULKAN {
            let results = codec_vulkan::detect(options.show_encoder, options.show_decoder)?
                .into_iter()
                .map(|item| CodecResult {
                    gpu: item.gpu,
                    decoders: CodecType(item.decoders),
                    encoders: CodecType(item.encoders),
                    platform_api: item.platform_api,
                });
            return Ok(results.collect());
        }
        if options.api == CODEC_API_VDPAU {
            return Err("Both libva and libvdpau fail to initialize");
        }
        let results = codec_va::detect(options.show_encoder, options.show_decoder)?.into_iter().map(
            |item| CodecResult {
                gpu: item.gpu,
                decoders: CodecType(item.decoders),
                encoders: CodecType(item.encoders),
                platform_api: item.platform_api,
            },
        );
        Ok(results.collect())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = options;
        Err("Both libva and libvdpau fail to initialize")
    }
}

/// Module options: showType both, splitGPU off, api auto (ffInitCodecOptions).
#[derive(Default)]
pub(crate) struct CodecOptions {
    split_gpu: bool,
    show_encoder: bool,
    show_decoder: bool,
    api: u8,
    errors: Vec<String>,
}

impl CodecOptions {
    fn from_instance(instance: &Instance) -> Self {
        let mut options = Self { show_encoder: true, show_decoder: true, ..Self::default() };
        let Some(entry) = instance.entry else {
            return options;
        };
        let crate::jsonc::Value::Object(entries) = entry else {
            return options;
        };
        for (key, value) in entries {
            match key.as_str() {
                "splitGPU" => options.split_gpu = value.as_bool().unwrap_or(false),
                "useVulkan" => {
                    if value.as_bool() == Some(true) {
                        options.errors.push(
                            "useVulkan is deprecated, please use 'api: vulkan' instead".to_string(),
                        );
                        options.api = CODEC_API_VULKAN;
                    }
                },
                "api" => {
                    let parsed = match value {
                        crate::jsonc::Value::Str(text) => match text.to_ascii_lowercase().as_str() {
                            "auto" => Ok(CODEC_API_AUTO),
                            "va-api" => Ok(CODEC_API_VA_API),
                            "vdpau" => Ok(CODEC_API_VDPAU),
                            "vulkan" => Ok(CODEC_API_VULKAN),
                            _ => Err("Invalid enum string"),
                        },
                        crate::jsonc::Value::UInt(code) => match u8::try_from(*code) {
                            Ok(CODEC_API_AUTO | CODEC_API_VA_API | CODEC_API_VDPAU | CODEC_API_VULKAN) => {
                                Ok(*code as u8)
                            },
                            _ => Err("Invalid enum integer"),
                        },
                        crate::jsonc::Value::Int(code) => match *code {
                            0 => Ok(CODEC_API_AUTO),
                            1 => Ok(CODEC_API_VA_API),
                            2 => Ok(CODEC_API_VDPAU),
                            7 => Ok(CODEC_API_VULKAN),
                            _ => Err("Invalid enum integer"),
                        },
                        _ => Err("Invalid enum value type; must be a string or integer"),
                    };
                    match parsed {
                        Ok(api) => options.api = api,
                        Err(error) => options.errors.push(format!("Invalid api value: {error}")),
                    }
                },
                "showType" => {
                    let parsed = match value {
                        crate::jsonc::Value::Str(text) => match text.to_ascii_lowercase().as_str() {
                            "encoder" => Ok((true, false)),
                            "decoder" => Ok((false, true)),
                            "both" => Ok((true, true)),
                            _ => Err("Invalid enum string"),
                        },
                        crate::jsonc::Value::UInt(code) => match *code {
                            1 => Ok((true, false)),
                            2 => Ok((false, true)),
                            3 => Ok((true, true)),
                            _ => Err("Invalid enum integer"),
                        },
                        crate::jsonc::Value::Int(code) => match *code {
                            1 => Ok((true, false)),
                            2 => Ok((false, true)),
                            3 => Ok((true, true)),
                            _ => Err("Invalid enum integer"),
                        },
                        _ => Err("Invalid enum value type; must be a string or integer"),
                    };
                    match parsed {
                        Ok((encoder, decoder)) => {
                            options.show_encoder = encoder;
                            options.show_decoder = decoder;
                        },
                        Err(error) => options.errors.push(format!("Invalid showType value: {error}")),
                    }
                },
                _ => {},
            }
        }
        options
    }
}

/// printCodecLine: "Codec (Direction - gpu)" when the device string is
/// non-empty, "Codec (Direction)" otherwise; empty lists print "None".
fn codec_row(
    instance: &Instance,
    index: u32,
    direction: &str,
    gpu: &str,
    platform_api: &str,
    types: CodecType,
) -> Row {
    let mut names = Vec::new();
    for type_ in VA_TYPES {
        if types.0 & type_.0 != 0 {
            names.push(codec_type_name(type_).to_string());
        }
    }
    let key = if gpu.is_empty() {
        format!("{} ({direction})", instance.display_name("codec"))
    } else {
        format!("{} ({direction} - {gpu})", instance.display_name("codec"))
    };
    let value = if let Some(format) = crate::modules::entry_format(instance.entry) {
        let args = [
            crate::format_args::FormatArg { name: "gpu", value: crate::format_args::ArgValue::Str(gpu) },
            crate::format_args::FormatArg { name: "direction", value: crate::format_args::ArgValue::Str(direction) },
            crate::format_args::FormatArg { name: "types", value: crate::format_args::ArgValue::List(&names) },
            crate::format_args::FormatArg { name: "platform-api", value: crate::format_args::ArgValue::Str(platform_api) },
        ];
        crate::format_args::parse_format_string(
            format,
            &args,
            args.len() as u32,
            &crate::format_args::EngineEnv::new(instance),
        )
    } else if names.is_empty() {
        "None".to_string()
    } else {
        names.join(", ")
    };
    Row::new(&key, value).with_key_args(vec![
        crate::modules::RowKeyArg::uint("index", index),
        crate::modules::RowKeyArg::text("gpu", gpu),
        crate::modules::RowKeyArg::text("direction", direction),
    ])
}

/// ffPrintCodec: with splitGPU, one Encoder/Decoder row per device; else
/// the devices merged with an empty gpu string.
pub fn run(instance: &Instance) -> Vec<Row> {
    let options = CodecOptions::from_instance(instance);
    let mut rows: Vec<Row> = options
        .errors
        .iter()
        .map(|error| Row::error(instance.display_name("codec"), error.clone()))
        .collect();
    let Ok(results) = detect(&options) else {
        // The load/detection error rows are hidden by default.
        return rows;
    };
    if results.is_empty() {
        // "No hardware video acceleration found" is hidden by default.
        return rows;
    }

    if options.split_gpu {
        for (i, result) in results.iter().enumerate() {
            // Upstream numbers GPU results, not the two Encoder/Decoder
            // rows they expand into; both share the same {index}.
            let index = crate::modules::numbered_index(i, results.len());
            if options.show_encoder {
                rows.push(codec_row(instance, index, "Encoder", &result.gpu, result.platform_api, result.encoders));
            }
            if options.show_decoder {
                rows.push(codec_row(instance, index, "Decoder", &result.gpu, result.platform_api, result.decoders));
            }
        }
    } else {
        let mut merged = CodecResult {
            gpu: String::new(),
            decoders: CodecType(0),
            encoders: CodecType(0),
            platform_api: "",
        };
        for result in &results {
            merged.decoders.0 |= result.decoders.0;
            merged.encoders.0 |= result.encoders.0;
            merged.platform_api = result.platform_api;
        }
        if options.show_encoder {
            rows.push(codec_row(instance, 0, "Encoder", &merged.gpu, merged.platform_api, merged.encoders));
        }
        if options.show_decoder {
            rows.push(codec_row(instance, 0, "Decoder", &merged.gpu, merged.platform_api, merged.decoders));
        }
    }
    rows
}

/// ffGenerateCodecJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    let options = CodecOptions::from_instance(instance);
    match detect(&options) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(results) => {
            let mut arr = Json::Array(Vec::new());
            for result in &results {
                let mut obj = Json::obj();
                obj.push("gpu", result.gpu.clone());

                let mut encoders = Json::Array(Vec::new());
                let mut decoders = Json::Array(Vec::new());
                for type_ in VA_TYPES {
                    if result.encoders.0 & type_.0 != 0 {
                        encoders.push_value(codec_type_name(type_));
                    }
                    if result.decoders.0 & type_.0 != 0 {
                        decoders.push_value(codec_type_name(type_));
                    }
                }
                obj.push("encoders", encoders);
                obj.push("decoders", decoders);
                obj.push("platformApi", result.platform_api);
                arr.push_value(obj);
            }
            JsonOutcome::Result(arr)
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn joins_codec_names() {
        let names: Vec<&str> = super::VA_TYPES
            .iter()
            .filter(|t| super::AV1.0 & t.0 != 0 || super::H264.0 & t.0 != 0)
            .map(|t| super::codec_type_name(*t))
            .collect();
        assert_eq!(names, ["H.264", "AV1"]);
    }
}
