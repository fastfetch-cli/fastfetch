#include "common/printing.h"
#include "common/jsonconfig.h"
#include "common/strutil.h"
#include "detection/poweradapter/poweradapter.h"
#include "modules/poweradapter/poweradapter.h"

bool ffPrintPowerAdapter(FFPowerAdapterOptions* options) {
    FF_LIST_AUTO_DESTROY results = ffListCreate();

    const char* error = ffDetectPowerAdapter(&results);

    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(PowerAdapter), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        return false;
    }

    if (results.length == 0) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(PowerAdapter), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "No power adapters found");
        return false;
    }

    for (uint8_t i = 0; i < (uint8_t) results.length; i++) {
        FFPowerAdapterResult* result = FF_LIST_GET(FFPowerAdapterResult, results, i);

        if (options->moduleArgs.outputFormat.length == 0) {
            ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(PowerAdapter), i, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);

            if (result->name.length > 0) {
                puts(result->name.chars);
            } else {
                printf("%dW\n", result->watts);
            }
        } else {
            FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(PowerAdapter), i, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, ((FFformatarg[]) {
                                                                                                                      FF_ARG(result->watts, "watts"),
                                                                                                                      FF_ARG(result->name, "name"),
                                                                                                                      FF_ARG(result->manufacturer, "manufacturer"),
                                                                                                                      FF_ARG(result->modelName, "model-name"),
                                                                                                                      FF_ARG(result->description, "description"),
                                                                                                                      FF_ARG(result->serial, "serial"),
                                                                                                                  }));
        }

        ffStrbufDestroy(&result->manufacturer);
        ffStrbufDestroy(&result->description);
        ffStrbufDestroy(&result->modelName);
        ffStrbufDestroy(&result->name);
        ffStrbufDestroy(&result->serial);
    }

    return true;
}

[[gnu::cold]]
void ffGeneratePowerAdapterJsonConfig(FFPowerAdapterOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);
}

void ffParsePowerAdapterJsonObject(FFPowerAdapterOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(PowerAdapter), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

bool ffGeneratePowerAdapterJsonResult([[maybe_unused]] FFPowerAdapterOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FF_LIST_AUTO_DESTROY results = ffListCreate();

    const char* error = ffDetectPowerAdapter(&results);

    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_val* arr = yyjson_mut_obj_add_arr(doc, module, "result");
    FF_LIST_FOR_EACH (FFPowerAdapterResult, item, results) {
        yyjson_mut_val* obj = yyjson_mut_arr_add_obj(doc, arr);
        yyjson_mut_obj_add_strbuf(doc, obj, "description", &item->description);
        yyjson_mut_obj_add_strbuf(doc, obj, "manufacturer", &item->manufacturer);
        yyjson_mut_obj_add_strbuf(doc, obj, "modelName", &item->modelName);
        yyjson_mut_obj_add_strbuf(doc, obj, "name", &item->name);
        yyjson_mut_obj_add_strbuf(doc, obj, "serial", &item->serial);
        yyjson_mut_obj_add_int(doc, obj, "watts", item->watts);
    }

    FF_LIST_FOR_EACH (FFPowerAdapterResult, item, results) {
        ffStrbufDestroy(&item->manufacturer);
        ffStrbufDestroy(&item->description);
        ffStrbufDestroy(&item->modelName);
        ffStrbufDestroy(&item->name);
        ffStrbufDestroy(&item->serial);
    }

    return true;
}

void ffInitPowerAdapterOptions(FFPowerAdapterOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰚥");
}

void ffDestroyPowerAdapterOptions(FFPowerAdapterOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

FFModuleBaseInfo ffPowerAdapterModuleInfo = {
    .name = "PowerAdapter",
    .description = "Print power adapter name and charging watts",
    .displayName = {
        .en = "Power Adapter",
        .ar = "محول الطاقة",
        .cs = "Napájecí adaptér",
        .de = "Netzteil",
        .es = "Adaptador de corriente",
        .fi = "Virta-adapteri",
        .fr = "Adaptateur secteur",
        .gl = "Adaptador de corrente",
        .he = "מתאם מתח",
        .id = "Adaptor Daya",
        .it = "Alimentatore",
        .ja = "電源アダプター",
        .ko = "전원 어댑터",
        .pl = "Zasilacz",
        .pt = "Fonte de alimentação",
        .ru = "Адаптер питания",
        .tr = "Güç Adaptörü",
        .uk = "Блок живлення",
        .vi = "Bộ chuyển đổi nguồn",
        .zh_CN = "电源适配器",
        .zh_TW = "電源轉接器",
    },
    .initOptions = (void*) ffInitPowerAdapterOptions,
    .destroyOptions = (void*) ffDestroyPowerAdapterOptions,
    .parseJsonObject = (void*) ffParsePowerAdapterJsonObject,
    .printModule = (void*) ffPrintPowerAdapter,
    .generateJsonResult = (void*) ffGeneratePowerAdapterJsonResult,
    .generateJsonConfig = (void*) ffGeneratePowerAdapterJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]) {
        { "Power adapter watts", "watts" },
        { "Power adapter name", "name" },
        { "Power adapter manufacturer", "manufacturer" },
        { "Power adapter model name", "model-name" },
        { "Power adapter description", "description" },
        { "Power adapter serial number", "serial" },
    })),
    .defaultOrder = 460,
};
