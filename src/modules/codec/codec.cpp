extern "C" {
#include "common/printing.h"
#include "common/jsonconfig.h"
#include "detection/codec/codec.h"
#include "modules/codec/codec.h"
}
#include "common/format.hpp"
#include "common/option.hpp"

static const char* ffCodecTypeToString(FFCodecType type) {
    switch (type) {
        case FF_CODEC_TYPE_H261:
            return "H.261";
        case FF_CODEC_TYPE_H263:
            return "H.263";
        case FF_CODEC_TYPE_MJPEG:
            return "MJPEG";
        case FF_CODEC_TYPE_MPEG1:
            return "MPEG-1";
        case FF_CODEC_TYPE_MPEG2:
            return "MPEG-2";
        case FF_CODEC_TYPE_DIVX_XVID:
            return "DivX / Xvid";
        case FF_CODEC_TYPE_H264:
            return "H.264";
        case FF_CODEC_TYPE_WMV8:
            return "WMV-8";
        case FF_CODEC_TYPE_WMV9:
            return "WMV-9";
        case FF_CODEC_TYPE_VC1:
            return "VC-1";
        case FF_CODEC_TYPE_VP8:
            return "VP8";
        case FF_CODEC_TYPE_HEVC:
            return "HEVC / H.265";
        case FF_CODEC_TYPE_VP9:
            return "VP9";
        case FF_CODEC_TYPE_AV1:
            return "AV1";
        case FF_CODEC_TYPE_VVC:
            return "VVC / H.266";
        case FF_CODEC_TYPE_DOLBY_VISION_HEVC:
            return "Dolby Vision (HEVC)";
        case FF_CODEC_TYPE_PRORES:
            return "Apple ProRes";
        case FF_CODEC_TYPE_PRORES_RAW:
            return "Apple ProRes RAW";
        case FF_CODEC_TYPE_UNKNOWN:
        default:
            return "Unknown";
    }
}

static bool printCodecLine(const FFCodecOptions* options, uint8_t index, FFstrbuf* gpu, const char* direction, FFCodecType types, const char* platformApi) {
    FF_STRBUF_AUTO_DESTROY key = ffStrbufCreate();
    if (options->moduleArgs.key.length == 0) {
        if (gpu->length > 0) {
            ffStrbufSetF(&key, "%s (%s - %s)", FF_MODULE_GET_DISPLAY_NAME(Codec), direction, gpu->chars);
        } else {
            ffStrbufSetF(&key, "%s (%s)", FF_MODULE_GET_DISPLAY_NAME(Codec), direction);
        }
    } else {
        const FFformatarg args[] = {
            ffFormatArg(index, "index"),
            ffFormatArg(*gpu, "gpu"),
            ffFormatArg(direction, "direction"),
            ffFormatArg(options->moduleArgs.keyIcon, "icon"),
            ffFormatArg(FF_MODULE_GET_DISPLAY_NAME(Codec), "module-name"),
        };
        FF_PARSE_FORMAT_STRING_CHECKED(&key, &options->moduleArgs.key, args)
    }

    if (options->moduleArgs.outputFormat.length == 0) {
        FF_STRBUF_AUTO_DESTROY typesJoined = ffStrbufCreate();
        for (uint32_t type = FF_CODEC_TYPE_H261; type <= FF_CODEC_TYPE_MAX; type <<= 1) {
            if ((types & type) == 0) {
                continue;
            }
            if (typesJoined.length > 0) {
                ffStrbufAppendS(&typesJoined, ", ");
            }
            ffStrbufAppendS(&typesJoined, ffCodecTypeToString(static_cast<FFCodecType>(type)));
        }
        ffPrintLogoAndKey(key.chars, 0, &options->moduleArgs, FF_PRINT_TYPE_NO_CUSTOM_KEY);
        puts(typesJoined.length ? typesJoined.chars : "None");
    } else {
        struct TypeList {
            ff::FFlist<FFstrbuf> value{};
            ~TypeList() { value.destroy(); }
        } typeList;
        for (uint32_t type = FF_CODEC_TYPE_H261; type <= FF_CODEC_TYPE_MAX; type <<= 1) {
            if ((types & type) == 0) {
                continue;
            }
            FFstrbuf* item = typeList.value.add();
            if (!item) {
                ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Codec), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Failed to allocate codec type list");
                return false;
            }
            ffStrbufInitStatic(item, ffCodecTypeToString(static_cast<FFCodecType>(type)));
        }
        const FFFormatListView listView(typeList.value);
        const FFformatarg args[] = {
            ffFormatArg(*gpu, "gpu"),
            ffFormatArg(direction, "direction"),
            ffFormatArg(listView, "types"),
            ffFormatArg(platformApi, "platform-api"),
        };
        FF_PRINT_FORMAT_CHECKED(key.chars, 0, &options->moduleArgs, FF_PRINT_TYPE_NO_CUSTOM_KEY, args)
    }
    return true;
}

bool ffPrintCodec(FFCodecOptions* options) {
    FF_LIST_AUTO_DESTROY result = ffListCreate();
    const char* error = ffDetectCodec(options, &result);

    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Codec), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        return false;
    }

    if (result.length == 0) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Codec), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "No hardware video acceleration found");
        return false;
    }

    FF_STRBUF_AUTO_DESTROY key = ffStrbufCreate();
    bool success = true;
    if (options->splitGPU) {
        for (uint32_t i = 0; i < result.length; ++i) {
            FFCodecResult* item = FF_LIST_GET(FFCodecResult, result, i);
            uint8_t index = (uint8_t) (result.length == 1 ? 0 : i + 1);
            if (options->showType & FF_CODEC_SHOW_TYPE_ENCODER) {
                success = printCodecLine(options, index, &item->gpu, "Encoder", item->encoders, item->platformApi) && success;
            }
            if (options->showType & FF_CODEC_SHOW_TYPE_DECODER) {
                success = printCodecLine(options, index, &item->gpu, "Decoder", item->decoders, item->platformApi) && success;
            }
        }
    } else {
        FFCodecResult merged = {ffStrbufCreate(), FF_CODEC_TYPE_NONE, FF_CODEC_TYPE_NONE, nullptr};

        FF_LIST_FOR_EACH (FFCodecResult, item, result) {
            merged.decoders = static_cast<FFCodecType>(merged.decoders | item->decoders);
            merged.encoders = static_cast<FFCodecType>(merged.encoders | item->encoders);
            merged.platformApi = item->platformApi;
        }
        if (options->showType & FF_CODEC_SHOW_TYPE_ENCODER) {
            success = printCodecLine(options, 0, &merged.gpu, "Encoder", merged.encoders, merged.platformApi) && success;
        }
        if (options->showType & FF_CODEC_SHOW_TYPE_DECODER) {
            success = printCodecLine(options, 0, &merged.gpu, "Decoder", merged.decoders, merged.platformApi) && success;
        }
    }

    FF_LIST_FOR_EACH (FFCodecResult, item, result) {
        ffStrbufDestroy(&item->gpu);
    }
    return success;
}

void ffParseCodecJsonObject(FFCodecOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "splitGPU")) {
            options->splitGPU = yyjson_get_bool(val);
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "useVulkan")) {
            options->useVulkan = yyjson_get_bool(val);
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "showType")) {
            int value;
            FFKeyValuePair pairs[] = {
                { "encoder", FF_CODEC_SHOW_TYPE_ENCODER },
                { "decoder", FF_CODEC_SHOW_TYPE_DECODER },
                { "both", FF_CODEC_SHOW_TYPE_BOTH },
                {},
            };
            const char* error = ffJsonConfigParseEnum(val, &value, pairs);
            if (error) {
                ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Codec), 0, nullptr, FF_PRINT_TYPE_NO_CUSTOM_KEY, "Invalid %s value: %s", unsafe_yyjson_get_str(key), error);
            } else {
                options->showType = (FFCodecShowType) value;
            }
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Codec), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateCodecJsonConfig(FFCodecOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);
    yyjson_mut_obj_add_bool(doc, module, "splitGPU", options->splitGPU);
    yyjson_mut_obj_add_bool(doc, module, "useVulkan", options->useVulkan);
    switch (options->showType) {
        case FF_CODEC_SHOW_TYPE_ENCODER:
            yyjson_mut_obj_add_str(doc, module, "showType", "encoder");
            break;
        case FF_CODEC_SHOW_TYPE_DECODER:
            yyjson_mut_obj_add_str(doc, module, "showType", "decoder");
            break;
        case FF_CODEC_SHOW_TYPE_BOTH:
            yyjson_mut_obj_add_str(doc, module, "showType", "both");
            break;
        default:
            break;
    }
}

bool ffGenerateCodecJsonResult(FFCodecOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FF_LIST_AUTO_DESTROY result = ffListCreate();
    const char* error = ffDetectCodec(options, &result);

    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_val* arr = yyjson_mut_obj_add_arr(doc, module, "result");

    FF_LIST_FOR_EACH (FFCodecResult, item, result) {
        yyjson_mut_val* obj = yyjson_mut_arr_add_obj(doc, arr);
        yyjson_mut_obj_add_strbuf(doc, obj, "gpu", &item->gpu);

        yyjson_mut_val* encoders = yyjson_mut_obj_add_arr(doc, obj, "encoders");
        yyjson_mut_val* decoders = yyjson_mut_obj_add_arr(doc, obj, "decoders");

        for (uint32_t type = FF_CODEC_TYPE_UNKNOWN; type <= FF_CODEC_TYPE_MAX; type <<= 1) {
            if (item->encoders & type) {
                yyjson_mut_arr_add_str(doc, encoders, ffCodecTypeToString(static_cast<FFCodecType>(type)));
            }
            if (item->decoders & type) {
                yyjson_mut_arr_add_str(doc, decoders, ffCodecTypeToString(static_cast<FFCodecType>(type)));
            }
        }
        yyjson_mut_obj_add_str(doc, obj, "platformApi", item->platformApi);
    }

    FF_LIST_FOR_EACH (FFCodecResult, item, result) {
        ffStrbufDestroy(&item->gpu);
    }
    return true;
}

void ffInitCodecOptions(FFCodecOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰈫");
    options->splitGPU = false;
    options->useVulkan = false;
    options->showType = FF_CODEC_SHOW_TYPE_BOTH;
}

void ffDestroyCodecOptions(FFCodecOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

class CodecModuleOptions final : public FFModuleOptions {
public:
    CodecModuleOptions() { ffInitCodecOptions(&options); }
    ~CodecModuleOptions() { ffDestroyCodecOptions(&options); }

    void parseJsonObject(yyjson_val* module) override { ffParseCodecJsonObject(&options, module); }
    bool printModule() override { return ffPrintCodec(&options); }
    bool generateJsonResult(yyjson_mut_doc* doc, yyjson_mut_val* module) override {
        return ffGenerateCodecJsonResult(&options, doc, module);
    }
    void generateJsonConfig(yyjson_mut_doc* doc, yyjson_mut_val* module) override {
        ffGenerateCodecJsonConfig(&options, doc, module);
    }

private:
    FFCodecOptions options;
};

static void initCodecOptions(void* storage) {
    (void) ffConstructOptions<CodecModuleOptions>(storage);
}
static void destroyCodecOptions(void* storage) {
    ffDestroyOptions<CodecModuleOptions>(ffOptionsFromStorage<CodecModuleOptions>(storage));
}
static void parseCodecJsonObject(void* storage, yyjson_val* module) {
    ffOptionsFromStorage<CodecModuleOptions>(storage)->parseJsonObject(module);
}
static bool printCodec(void* storage) {
    return ffOptionsFromStorage<CodecModuleOptions>(storage)->printModule();
}
static bool generateCodecJsonResult(void* storage, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    return ffOptionsFromStorage<CodecModuleOptions>(storage)->generateJsonResult(doc, module);
}
static void generateCodecJsonConfig(void* storage, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffOptionsFromStorage<CodecModuleOptions>(storage)->generateJsonConfig(doc, module);
}

static FFModuleFormatArg codecFormatArgs[] = {
    { "GPU name *", "gpu" },
    { "Decoder / Encoder *", "direction" },
    { "Compatibility alias of codec types", "types" },
    { "Platform API used for detection", "platform-api" },
};

FFModuleBaseInfo ffCodecModuleInfo = {
    "Codec",
    "Print hardware video acceleration codec types (decode / encode)",
    {
        "Codec",
        "الترميز",
        "Kodek",
        "Codec",
        "Códec",
        "Koodekki",
        "Codec",
        "Códec",
        "קודק",
        "Kodek",
        "Codec",
        "コーデック",
        "코덱",
        "Kodek",
        "Codec",
        "Кодек",
        "Kodek",
        "Кодек",
        "Codec",
        "编解码器",
        "編解碼器",
    },
    initCodecOptions,
    destroyCodecOptions,
    parseCodecJsonObject,
    printCodec,
    generateCodecJsonResult,
    generateCodecJsonConfig,
    {codecFormatArgs, ARRAY_SIZE(codecFormatArgs)},
    38,
};
