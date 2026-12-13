#include "common/printing.h"
#include "common/jsonconfig.h"
#include "detection/powerprofile/powerprofile.h"
#include "modules/powerprofile/powerprofile.h"

static void initResult(FFPowerProfileResult* result) {
    ffStrbufInit(&result->profile);
    ffStrbufInit(&result->scheme);
    ffStrbufInit(&result->overlay);
    result->source = nullptr;
}

static void destroyResult(FFPowerProfileResult* result) {
    ffStrbufDestroy(&result->profile);
    ffStrbufDestroy(&result->scheme);
    ffStrbufDestroy(&result->overlay);
}

bool ffPrintPowerProfile(FFPowerProfileOptions* options) {
    FFPowerProfileResult result;
    initResult(&result);

    const char* error = ffDetectPowerProfile(&result);
    if (error) {
        destroyResult(&result);
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(PowerProfile), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        return false;
    }

    if (options->moduleArgs.outputFormat.length == 0) {
        ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(PowerProfile), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);
        puts(result.profile.chars);
    } else {
        FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(PowerProfile), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, ((FFformatarg[]) {
                                                                                                                              FF_ARG(result.profile, "profile"),
                                                                                                                              FF_ARG(result.source, "source"),
                                                                                                                              FF_ARG(result.scheme, "scheme"),
                                                                                                                              FF_ARG(result.overlay, "overlay"),
                                                                                                                          }));
    }

    destroyResult(&result);
    return true;
}

[[gnu::cold]]
void ffGeneratePowerProfileJsonConfig(FFPowerProfileOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);
}

void ffParsePowerProfileJsonObject(FFPowerProfileOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(PowerProfile), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

bool ffGeneratePowerProfileJsonResult([[maybe_unused]] FFPowerProfileOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FFPowerProfileResult result;
    initResult(&result);

    const char* error = ffDetectPowerProfile(&result);
    if (error) {
        destroyResult(&result);
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_val* obj = yyjson_mut_obj_add_obj(doc, module, "result");
    yyjson_mut_obj_add_strbuf(doc, obj, "profile", &result.profile);
    yyjson_mut_obj_add_str(doc, obj, "source", result.source ? result.source : "");
    yyjson_mut_obj_add_strbuf(doc, obj, "scheme", &result.scheme);
    yyjson_mut_obj_add_strbuf(doc, obj, "overlay", &result.overlay);

    destroyResult(&result);
    return true;
}

void ffInitPowerProfileOptions(FFPowerProfileOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "\uf0e7");
}

void ffDestroyPowerProfileOptions(FFPowerProfileOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

FFModuleBaseInfo ffPowerProfileModuleInfo = {
    .name = "PowerProfile",
    .description = "Print the active OS power profile",
    .displayName = {
        .en = "Power Profile",
        .ar = "ملف الطاقة",
        .cs = "Profil napájení",
        .de = "Energieprofil",
        .es = "Perfil de energía",
        .fi = "Tehoprofiili",
        .fr = "Profil d'alimentation",
        .gl = "Perfil de enerxía",
        .he = "פרופיל צריכת חשמל",
        .id = "Profil Daya",
        .it = "Profilo di alimentazione",
        .ja = "電源プロファイル",
        .ko = "전원 프로필",
        .pl = "Profil zasilania",
        .pt = "Perfil de energia",
        .ru = "Профиль питания",
        .tr = "Güç Profili",
        .uk = "Профіль живлення",
        .vi = "Cấu hình nguồn",
        .zh_CN = "电源策略",
        .zh_TW = "電源策略",
    },
    .initOptions = (void*) ffInitPowerProfileOptions,
    .destroyOptions = (void*) ffDestroyPowerProfileOptions,
    .parseJsonObject = (void*) ffParsePowerProfileJsonObject,
    .printModule = (void*) ffPrintPowerProfile,
    .generateJsonResult = (void*) ffGeneratePowerProfileJsonResult,
    .generateJsonConfig = (void*) ffGeneratePowerProfileJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]) {
        { "Power profile name", "profile" },
        { "Detection source", "source" },
        { "Windows power scheme name, or Custom", "scheme" },
        { "Windows power overlay name", "overlay" },
    })),
    .defaultOrder = 465,
};
