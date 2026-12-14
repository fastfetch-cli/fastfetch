#include "common/printing.h"
#include "common/jsonconfig.h"
#include "common/percent.h"
#include "common/strutil.h"
#include "detection/loadavg/loadavg.h"
#include "detection/cpu/cpu.h"
#include "modules/loadavg/loadavg.h"

bool ffPrintLoadavg(FFLoadavgOptions* options) {
    double result[3] = { 0.0 / 0.0, 0.0 / 0.0, 0.0 / 0.0 };

    const char* error = ffDetectLoadavg(result);
    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Loadavg), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        return false;
    }

    if (options->moduleArgs.outputFormat.length == 0) {
        if (options->compact) {
            ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(Loadavg), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);
            printf("%.*f, %.*f, %.*f\n", options->ndigits, result[0], options->ndigits, result[1], options->ndigits, result[2]);
        } else {
            FFCPUResult cpu = {
                .temperature = FF_CPU_TEMP_UNSET,
                .frequencyMax = 0,
                .frequencyBase = 0,
                .name = ffStrbufCreate(),
                .vendor = ffStrbufCreate(),
            };
            ffDetectCPU(&(FFCPUOptions) {}, &cpu);

            FF_STRBUF_AUTO_DESTROY buffer = ffStrbufCreate();
            for (uint32_t index = 0; index < 3; index++) {
                uint32_t duration = index == 0 ? 1 : index == 1 ? 5
                                                                : 15;
                if (options->moduleArgs.key.length == 0) {
                    ffStrbufSetF(&buffer, "%s (%d min)", FF_MODULE_GET_DISPLAY_NAME(Loadavg), duration);
                } else {
                    ffStrbufClear(&buffer);
                    FF_PARSE_FORMAT_STRING_CHECKED(&buffer, &options->moduleArgs.key, ((FFformatarg[]) {
                                                                                          FF_ARG(index, "index"),
                                                                                          FF_ARG(duration, "duration"),
                                                                                          FF_ARG(options->moduleArgs.keyIcon, "icon"),
                                                                                          FF_ARG(FF_MODULE_GET_DISPLAY_NAME(Loadavg), "module-name"),
                                                                                      }));
                }

                ffPrintLogoAndKey(buffer.chars, 0, &options->moduleArgs, FF_PRINT_TYPE_NO_CUSTOM_KEY);

                ffStrbufClear(&buffer);
                double percent = result[index] * 100 / cpu.coresOnline;
                FFPercentageTypeFlags percentType = options->percent.type == 0 ? instance.config.display.percentType : options->percent.type;

                if (percentType & FF_PERCENTAGE_TYPE_BAR_BIT) {
                    ffPercentAppendBar(&buffer, percent, options->percent, &options->moduleArgs);
                }

                if (!(percentType & FF_PERCENTAGE_TYPE_HIDE_OTHERS_BIT)) {
                    if (buffer.length > 0) {
                        ffStrbufAppendC(&buffer, ' ');
                    }
                    ffStrbufAppendF(&buffer, "%.*f", options->ndigits, result[index]);
                }

                if (percentType & FF_PERCENTAGE_TYPE_NUM_BIT) {
                    if (buffer.length > 0) {
                        ffStrbufAppendC(&buffer, ' ');
                    }
                    ffPercentAppendNum(&buffer, percent, options->percent, buffer.length > 0, &options->moduleArgs);
                }

                ffStrbufPutTo(&buffer, stdout);
            }
        }
    } else {
        FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(Loadavg), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, ((FFformatarg[]) {
                                                                                                            FF_ARG(result[0], "loadavg1"),
                                                                                                            FF_ARG(result[1], "loadavg2"),
                                                                                                            FF_ARG(result[2], "loadavg3"),
                                                                                                        }));
    }

    return true;
}

void ffParseLoadavgJsonObject(FFLoadavgOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "ndigits")) {
            // The schema documents 0..9 and the value ends up as the precision of `printf("%.*f")`,
            // so a wider value is not truncated to fit `uint8_t` silently any more.
            uint32_t ndigits = 0;
            if (!ffJsonConfigParseUInt32(val, &ndigits, 9)) {
                ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Loadavg), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Property 'ndigits' must be an integer between 0 and 9");
                continue;
            }
            options->ndigits = (uint8_t) ndigits;
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "compact")) {
            options->compact = yyjson_get_bool(val);
            continue;
        }

        if (ffPercentParseJsonObject(key, val, &options->percent)) {
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Loadavg), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateLoadavgJsonConfig(FFLoadavgOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);

    yyjson_mut_obj_add_uint(doc, module, "ndigits", options->ndigits);

    yyjson_mut_obj_add_bool(doc, module, "compact", options->compact);

    ffPercentGenerateJsonConfig(doc, module, options->percent);
}

bool ffGenerateLoadavgJsonResult([[maybe_unused]] FFLoadavgOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    double result[3] = { 0.0 / 0.0, 0.0 / 0.0, 0.0 / 0.0 };

    const char* error = ffDetectLoadavg(result);
    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_val* arr = yyjson_mut_obj_add_arr(doc, module, "result");
    for (size_t i = 0; i < 3; i++) {
        yyjson_mut_arr_add_real(doc, arr, result[i]);
    }

    return true;
}

void ffInitLoadavgOptions(FFLoadavgOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "");

    options->percent = (FFPercentageModuleConfig) { 50, 80, 0 };
    options->ndigits = 2;
    options->compact = true;
}

void ffDestroyLoadavgOptions(FFLoadavgOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

FFModuleBaseInfo ffLoadavgModuleInfo = {
    .name = "Loadavg",
    .description = "Print system load averages",
    .displayName = {
        .en = "Load Average",
        .ar = "متوسط الحمل",
        .cs = "Průměrná zátěž",
        .de = "Systemlast",
        .es = "Promedio de carga",
        .fi = "Kuormituksen Keskiarvo",
        .fr = "Charge moyenne",
        .gl = "Carga media",
        .he = "עומס ממוצע",
        .id = "Beban Rata-rata",
        .it = "Carico medio",
        .ja = "ロードアベレージ",
        .ko = "시스템 부하 평균",
        .pl = "Średnie obciążenie",
        .pt = "Média de carga",
        .ru = "Средняя нагрузка",
        .tr = "Sistem Yükü",
        .uk = "Середнє навантаження",
        .vi = "Tải trung bình",
        .zh_CN = "系统负载",
        .zh_TW = "系統負載",
    },
    .initOptions = (void*) ffInitLoadavgOptions,
    .destroyOptions = (void*) ffDestroyLoadavgOptions,
    .parseJsonObject = (void*) ffParseLoadavgJsonObject,
    .printModule = (void*) ffPrintLoadavg,
    .generateJsonResult = (void*) ffGenerateLoadavgJsonResult,
    .generateJsonConfig = (void*) ffGenerateLoadavgJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]) {
        { "Load average over 1min", "loadavg1" },
        { "Load average over 5min", "loadavg2" },
        { "Load average over 15min", "loadavg3" },
    })),
    .defaultOrder = 120,
};
