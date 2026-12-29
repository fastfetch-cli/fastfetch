#include "common/printing.h"
#include "common/jsonconfig.h"
#include "detection/dotfilemanager/dotfilemanager.h"
#include "modules/dotfilemanager/dotfilemanager.h"

static void destroyDotfileManagerResult(FFDotfileManagerResult* result) {
    ffStrbufDestroy(&result->name);
}

bool ffPrintDotfileManager(FFDotfileManagerOptions* options) {
    FFDotfileManagerResult result = {
        .name = ffStrbufCreate(),
    };
    const char* error = ffDetectDotfileManager(&result);

    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(DotfileManager), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        destroyDotfileManagerResult(&result);
        return false;
    }

    if (options->moduleArgs.outputFormat.length == 0) {
        ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(DotfileManager), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);
        ffStrbufWriteTo(&result.name, stdout);
        putchar('\n');
    } else {
        FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(DotfileManager), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, ((FFformatarg[]){
                                                                                                                                FF_ARG(result.name, "name"),
                                                                                                                            }));
    }

    destroyDotfileManagerResult(&result);

    return true;
}

void ffParseDotfileManagerJsonObject(FFDotfileManagerOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(DotfileManager), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateDotfileManagerJsonConfig(FFDotfileManagerOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);
}

bool ffGenerateDotfileManagerJsonResult([[maybe_unused]] FFDotfileManagerOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FFDotfileManagerResult result = {
        .name = ffStrbufCreate(),
    };

    const char* error = ffDetectDotfileManager(&result);

    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        destroyDotfileManagerResult(&result);
        return false;
    }

    yyjson_mut_val* obj = yyjson_mut_obj_add_obj(doc, module, "result");
    yyjson_mut_obj_add_strbuf(doc, obj, "name", &result.name);

    destroyDotfileManagerResult(&result);

    return true;
}

void ffInitDotfileManagerOptions(FFDotfileManagerOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰣫");
}

void ffDestroyDotfileManagerOptions(FFDotfileManagerOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

FFModuleBaseInfo ffDotfileManagerModuleInfo = {
    .name = "DotfileManager",
    .description = "Print the detected dotfile manager",
    .displayName = {
        .en = "Dotfile Manager",
        .ar = "مدير Dotfiles",
        .cs = "Správce dotfiles",
        .de = "Dotfiles-Manager",
        .es = "Gestor de dotfiles",
        .fi = "Pistetiedostojen hallinta",
        .fr = "Gestionnaire de dotfiles",
        .gl = "Xestor de dotfiles",
        .he = "מנהל Dotfiles",
        .id = "Manajer Dotfiles",
        .it = "Gestore di dotfiles",
        .ja = "ドットファイルマネージャー",
        .ko = "닷파일 관리자",
        .pl = "Menedżer dotfiles",
        .pt = "Gerenciador de dotfiles",
        .ru = "Менеджер dotfiles",
        .tr = "Dotfiles Yöneticisi",
        .uk = "Менеджер dotfiles",
        .vi = "Trình quản lý dotfiles",
        .zh_CN = "Dotfile 管理器",
        .zh_TW = "Dotfile 管理器",
    },
    .initOptions = (void*) ffInitDotfileManagerOptions,
    .destroyOptions = (void*) ffDestroyDotfileManagerOptions,
    .parseJsonObject = (void*) ffParseDotfileManagerJsonObject,
    .printModule = (void*) ffPrintDotfileManager,
    .generateJsonResult = (void*) ffGenerateDotfileManagerJsonResult,
    .generateJsonConfig = (void*) ffGenerateDotfileManagerJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]){
        { "Name", "name" },
    })),
    .defaultOrder = 731,
};
