#include "common/printing.h"
#include "common/jsonconfig.h"
#include "common/strutil.h"
#include "detection/terminalsize/terminalsize.h"
#include "modules/terminalsize/terminalsize.h"

bool ffPrintTerminalSize(FFTerminalSizeOptions* options) {
    FFTerminalSizeResult result = {};

    if (!ffDetectTerminalSize(&result, false)) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(TerminalSize), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Failed to detect terminal size");
        return false;
    }

    if (options->moduleArgs.outputFormat.length == 0) {
        ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(TerminalSize), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);
        printf("%u columns x %u rows", result.columns, result.rows);

        if (result.width != 0 && result.height != 0) {
            printf(" (%upx x %upx)", result.width, result.height);
        }

        putchar('\n');
    } else {
        FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(TerminalSize), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, ((FFformatarg[]) {
                                                                                                                  FF_ARG(result.rows, "rows"),
                                                                                                                  FF_ARG(result.columns, "columns"),
                                                                                                                  FF_ARG(result.width, "width"),
                                                                                                                  FF_ARG(result.height, "height"),
                                                                                                              }));
    }
    return true;
}

void ffParseTerminalSizeJsonObject(FFTerminalSizeOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(TerminalSize), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateTerminalSizeJsonConfig(FFTerminalSizeOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);
}

bool ffGenerateTerminalSizeJsonResult([[maybe_unused]] FFTerminalSizeOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FFTerminalSizeResult result;

    if (!ffDetectTerminalSize(&result, false)) {
        yyjson_mut_obj_add_str(doc, module, "error", "Failed to detect terminal size");
        return false;
    }

    yyjson_mut_val* obj = yyjson_mut_obj_add_obj(doc, module, "result");
    yyjson_mut_obj_add_uint(doc, obj, "columns", result.columns);
    yyjson_mut_obj_add_uint(doc, obj, "rows", result.rows);
    yyjson_mut_obj_add_uint(doc, obj, "width", result.width);
    yyjson_mut_obj_add_uint(doc, obj, "height", result.height);

    return true;
}

void ffInitTerminalSizeOptions(FFTerminalSizeOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰲎");
}

void ffDestroyTerminalSizeOptions(FFTerminalSizeOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

FFModuleBaseInfo ffTerminalSizeModuleInfo = {
    .name = "TerminalSize",
    .description = "Print the current terminal size",
    .displayName = {
        .en = "Terminal Size",
        .ar = "حجم الطرفية",
        .cs = "Velikost terminálu",
        .de = "Terminalgröße",
        .es = "Tamaño del terminal",
        .fi = "Terminaalin Koko",
        .fr = "Taille du terminal",
        .gl = "Tamaño do terminal",
        .he = "גודל טרמינל",
        .id = "Ukuran Terminal",
        .it = "Dimensioni terminale",
        .ja = "ターミナルサイズ",
        .ko = "터미널 크기",
        .pl = "Rozmiar terminala",
        .pt = "Tamanho do terminal",
        .ru = "Размер терминала",
        .tr = "Terminal Boyutu",
        .uk = "Розмір терміналу",
        .vi = "Kích thước Terminal",
        .zh_CN = "终端大小",
        .zh_TW = "終端機大小",
    },
    .initOptions = (void*) ffInitTerminalSizeOptions,
    .destroyOptions = (void*) ffDestroyTerminalSizeOptions,
    .parseJsonObject = (void*) ffParseTerminalSizeJsonObject,
    .printModule = (void*) ffPrintTerminalSize,
    .generateJsonResult = (void*) ffGenerateTerminalSizeJsonResult,
    .generateJsonConfig = (void*) ffGenerateTerminalSizeJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]) {
        { "Terminal rows", "rows" },
        { "Terminal columns", "columns" },
        { "Terminal width (in pixels)", "width" },
        { "Terminal height (in pixels)", "height" },
    })),
    .defaultOrder = 310,
};
