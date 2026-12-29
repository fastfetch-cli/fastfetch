#include "common/printing.h"
#include "common/jsonconfig.h"
#include "common/strutil.h"
#include "detection/wallpaper/wallpaper.h"
#include "modules/wallpaper/wallpaper.h"

static const char* getFileName(const FFstrbuf* path) {
    uint32_t index = ffStrbufLastIndexC(path,
#ifndef _WIN32
                         '/'
#else
                         '\\'
#endif
                         ) +
        1;
    return index >= path->length
        ? path->chars
        : path->chars + index;
}

bool ffPrintWallpaper(FFWallpaperOptions* options) {
    FF_LIST_AUTO_DESTROY results = ffListCreate();
    const char* error = ffDetectWallpaper(&results);

    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Wallpaper), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        ffWallpaperDestroyResults(&results);
        return false;
    }

    if (results.length == 0) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Wallpaper), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Failed to detect the current wallpaper path");
        ffWallpaperDestroyResults(&results);
        return false;
    }

    // All monitors showing the same wallpaper are printed as a single line, matching the output
    // of a single-monitor session.
    bool sameWallpaper = true;
    FFWallpaperResult* first = FF_LIST_FIRST(FFWallpaperResult, results);
    FF_LIST_FOR_EACH (FFWallpaperResult, result, results) {
        if (!ffStrbufEqual(&first->path, &result->path) || !ffStrbufEqual(&first->name, &result->name)) {
            sameWallpaper = false;
            break;
        }
    }
    uint32_t count = sameWallpaper ? 1 : results.length;

    FF_STRBUF_AUTO_DESTROY key = ffStrbufCreate();
    for (uint32_t i = 0; i < count; i++) {
        FFWallpaperResult* result = FF_LIST_GET(FFWallpaperResult, results, i);
        uint32_t moduleIndex = count == 1 ? 0 : i + 1;
        const char* filename = getFileName(&result->path);
        const char* name = result->name.length > 0 ? result->name.chars : filename;

        ffStrbufClear(&key);
        if (options->moduleArgs.key.length == 0) {
            if (moduleIndex > 0 && result->monitorName.length) {
                ffStrbufAppendF(&key, "%s (%s)", FF_MODULE_GET_DISPLAY_NAME(Wallpaper), result->monitorName.chars);
            } else if (moduleIndex > 0) {
                ffStrbufAppendF(&key, "%s (%u)", FF_MODULE_GET_DISPLAY_NAME(Wallpaper), (unsigned) moduleIndex);
            } else {
                ffStrbufAppendS(&key, FF_MODULE_GET_DISPLAY_NAME(Wallpaper));
            }
        } else {
            FF_PARSE_FORMAT_STRING_CHECKED(&key, &options->moduleArgs.key, ((FFformatarg[]) {
                                                                               FF_ARG(moduleIndex, "index"),
                                                                               FF_ARG(result->monitorName, "monitor-name"),
                                                                               FF_ARG(result->name, "name"),
                                                                               FF_ARG(options->moduleArgs.keyIcon, "icon"),
                                                                               FF_ARG(FF_MODULE_GET_DISPLAY_NAME(Wallpaper), "module-name"),
                                                                           }));
        }

        if (options->moduleArgs.outputFormat.length == 0) {
            ffPrintLogoAndKey(key.chars, 0, &options->moduleArgs, FF_PRINT_TYPE_NO_CUSTOM_KEY);
            puts(name);
        } else {
            FF_PRINT_FORMAT_CHECKED(key.chars, 0, &options->moduleArgs, FF_PRINT_TYPE_NO_CUSTOM_KEY, ((FFformatarg[]) {
                                                                                                          FF_ARG(filename, "file-name"),
                                                                                                          FF_ARG(result->path, "full-path"),
                                                                                                          FF_ARG(result->monitorName, "monitor-name"),
                                                                                                          FF_ARG(result->name, "name"),
                                                                                                      }));
        }
    }

    ffWallpaperDestroyResults(&results);
    return true;
}

void ffParseWallpaperJsonObject(FFWallpaperOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Wallpaper), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateWallpaperJsonConfig(FFWallpaperOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);
}

bool ffGenerateWallpaperJsonResult([[maybe_unused]] FFWallpaperOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FF_LIST_AUTO_DESTROY results = ffListCreate();
    const char* error = ffDetectWallpaper(&results);
    if (error || results.length == 0) {
        yyjson_mut_obj_add_str(doc, module, "error", error ? error : "Failed to detect the current wallpaper path");
        ffWallpaperDestroyResults(&results);
        return false;
    }

    yyjson_mut_val* arr = yyjson_mut_obj_add_arr(doc, module, "result");
    FF_LIST_FOR_EACH (FFWallpaperResult, result, results) {
        yyjson_mut_val* obj = yyjson_mut_arr_add_obj(doc, arr);
        yyjson_mut_obj_add_strbuf(doc, obj, "monitorName", &result->monitorName);
        yyjson_mut_obj_add_strbuf(doc, obj, "path", &result->path);
        yyjson_mut_obj_add_strbuf(doc, obj, "name", &result->name);
    }

    ffWallpaperDestroyResults(&results);
    return true;
}

void ffInitWallpaperOptions(FFWallpaperOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰸉");
}

void ffDestroyWallpaperOptions(FFWallpaperOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

FFModuleBaseInfo ffWallpaperModuleInfo = {
    .name = "Wallpaper",
    .description = "Print the file path of the current wallpaper",
    .displayName = {
        .en = "Wallpaper",
        .ar = "الخلفية",
        .cs = "Tapeta",
        .de = "Hintergrundbild",
        .es = "Fondo de pantalla",
        .fi = "Taustakuva",
        .fr = "Fond d'écran",
        .gl = "Fondo de escritorio",
        .he = "טפט",
        .id = "Wallpaper",
        .it = "Sfondo",
        .ja = "壁紙",
        .ko = "배경화면",
        .pl = "Tapeta",
        .pt = "Papel de parede",
        .ru = "Обои",
        .tr = "Duvar Kağıdı",
        .uk = "Шпалери",
        .vi = "Hình nền",
        .zh_CN = "壁纸",
        .zh_TW = "桌布",
    },
    .initOptions = (void*) ffInitWallpaperOptions,
    .destroyOptions = (void*) ffDestroyWallpaperOptions,
    .parseJsonObject = (void*) ffParseWallpaperJsonObject,
    .printModule = (void*) ffPrintWallpaper,
    .generateJsonResult = (void*) ffGenerateWallpaperJsonResult,
    .generateJsonConfig = (void*) ffGenerateWallpaperJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]) {
        { "File name", "file-name" },
        { "Full path", "full-path" },
        { "Wallpaper name *", "name" },
        { "Monitor name *", "monitor-name" },
    })),
    .defaultOrder = 280,
};
