#include "common/printing.h"
#include "common/jsonconfig.h"
#include "common/strutil.h"
#include "detection/weather/weather.h"
#include "modules/weather/weather.h"

bool ffPrintWeather(FFWeatherOptions* options) {
    FF_STRBUF_AUTO_DESTROY result = ffStrbufCreate();
    const char* error = ffDetectWeather(options, &result);

    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Weather), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        return false;
    }

    // Reject malformed UTF-8 and terminal control sequences, while allowing ANSI SGR colors and
    // emoji that the weather service may include. The JSON result path keeps the raw response.
    if (!ffUtf8StrIsTerminalSafe(result.chars, result.length, true)) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Weather), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Invalid or non-printable characters in server response");
        return false;
    }

    if (options->moduleArgs.outputFormat.length == 0) {
        ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(Weather), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);
        ffStrbufPutTo(&result, stdout);
    } else {
        FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(Weather), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, ((FFformatarg[]) {
                                                                                                            FF_ARG(result, "result"),
                                                                                                        }));
    }

    return true;
}

void ffParseWeatherJsonObject(FFWeatherOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "location")) {
            ffStrbufSetJsonVal(&options->location, val);
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "outputFormat")) {
            ffStrbufSetJsonVal(&options->outputFormat, val);
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "timeout")) {
            if (!ffJsonConfigParseUInt32(val, &options->timeout, UINT32_MAX)) {
                ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Weather), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Property 'timeout' must be a non-negative integer no greater than 4294967295");
            }
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Weather), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateWeatherJsonConfig(FFWeatherOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);

    yyjson_mut_obj_add_strbuf(doc, module, "location", &options->location);

    yyjson_mut_obj_add_strbuf(doc, module, "outputFormat", &options->outputFormat);

    yyjson_mut_obj_add_uint(doc, module, "timeout", options->timeout);
}

bool ffGenerateWeatherJsonResult(FFWeatherOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FF_STRBUF_AUTO_DESTROY result = ffStrbufCreate();
    const char* error = ffDetectWeather(options, &result);

    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_obj_add_strbuf(doc, module, "result", &result);

    return true;
}

void ffInitWeatherOptions(FFWeatherOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰖙");

    ffStrbufInit(&options->location);
    ffStrbufInitStatic(&options->outputFormat, "%t+-+%C+(%l)");
    options->timeout = 0;
}

void ffDestroyWeatherOptions(FFWeatherOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);

    ffStrbufDestroy(&options->location);
    ffStrbufDestroy(&options->outputFormat);
}

FFModuleBaseInfo ffWeatherModuleInfo = {
    .name = "Weather",
    .description = "Print weather information",
    .displayName = {
        .en = "Weather",
        .ar = "الطقس",
        .cs = "Počasí",
        .de = "Wetter",
        .es = "Tiempo",
        .fi = "Sää",
        .fr = "Météo",
        .gl = "Tempo",
        .he = "מזג אוויר",
        .id = "Cuaca",
        .it = "Meteo",
        .ja = "天気",
        .ko = "날씨",
        .pl = "Pogoda",
        .pt = "Clima",
        .ru = "Погода",
        .tr = "Hava Durumu",
        .uk = "Погода",
        .vi = "Thời tiết",
        .zh_CN = "天气",
        .zh_TW = "天氣",
    },
    .initOptions = (void*) ffInitWeatherOptions,
    .destroyOptions = (void*) ffDestroyWeatherOptions,
    .parseJsonObject = (void*) ffParseWeatherJsonObject,
    .printModule = (void*) ffPrintWeather,
    .generateJsonResult = (void*) ffGenerateWeatherJsonResult,
    .generateJsonConfig = (void*) ffGenerateWeatherJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]) {
        { "Weather result", "result" },
    })),
    .defaultOrder = 660,
};
