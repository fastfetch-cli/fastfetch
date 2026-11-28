#include "common/printing.h"
#include "common/jsonconfig.h"
#include "common/time.h"
#include "detection/installdate/installdate.h"
#include "modules/installdate/installdate.h"

bool ffPrintInstallDate(FFInstallDateOptions* options) {
    FFInstallDateResult result = {};

    const char* error = ffDetectInstallDate(&result);

    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(InstallDate), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        return false;
    }

    uint64_t nowMs = ffTimeGetNow();
    FFTimeGetAgeResult age = ffTimeGetAge(result.installTime, nowMs);

    if (options->moduleArgs.outputFormat.length == 0) {
        ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(InstallDate), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);

        // Default output: "X years, Y days (since YYYY-MM-DD)"
        if (age.years > 0) {
            printf("%u year%s, %u day%s", age.years, age.years == 1 ? "" : "s", age.daysOfYear, age.daysOfYear == 1 ? "" : "s");
        } else {
            printf("%u day%s", age.daysOfYear, age.daysOfYear == 1 ? "" : "s");
        }
        printf(" (since %s)\n", ffTimeToShortStr(result.installTime));
    } else {
        FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(InstallDate), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, ((FFformatarg[]) {
            FF_ARG(age.years, "years"),
            FF_ARG(age.daysOfYear, "days-of-year"),
            FF_ARG(age.yearsFraction, "years-fraction"),
            { FF_ARG_TYPE_STRING, ffTimeToShortStr(result.installTime), "install-date" },
            { FF_ARG_TYPE_STRING, ffTimeToFullStr(result.installTime), "install-date-full" },
            { FF_ARG_TYPE_STRING, result.source, "source" },
        }));
    }

    return true;
}

void ffParseInstallDateJsonObject(FFInstallDateOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(InstallDate), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateInstallDateJsonConfig(FFInstallDateOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);
}

bool ffGenerateInstallDateJsonResult([[maybe_unused]] FFInstallDateOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FFInstallDateResult result = {};
    const char* error = ffDetectInstallDate(&result);

    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_val* obj = yyjson_mut_obj_add_obj(doc, module, "result");
    yyjson_mut_obj_add_uint(doc, obj, "installTime", result.installTime);
    yyjson_mut_obj_add_strcpy(doc, obj, "installDate", ffTimeToFullStr(result.installTime));
    yyjson_mut_obj_add_str(doc, obj, "source", result.source);

    return true;
}

void ffInitInstallDateOptions(FFInstallDateOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰃭");
}

void ffDestroyInstallDateOptions(FFInstallDateOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

FFModuleBaseInfo ffInstallDateModuleInfo = {
    .name = "InstallDate",
    .description = "Print when the operating system was installed and how long ago",
    .displayName = {
        .en = "Install Date",
        .ar = "تاريخ التثبيت",
        .cs = "Datum instalace",
        .de = "Installationsdatum",
        .es = "Fecha de instalación",
        .fi = "Asennuspäivä",
        .fr = "Date d'installation",
        .gl = "Data de instalación",
        .he = "תאריך התקנה",
        .id = "Tanggal Instalasi",
        .it = "Data di installazione",
        .ja = "インストール日",
        .ko = "설치 날짜",
        .pl = "Data instalacji",
        .pt = "Data de instalação",
        .ru = "Дата установки",
        .tr = "Kurulum Tarihi",
        .uk = "Дата встановлення",
        .vi = "Ngày cài đặt",
        .zh_CN = "安装日期",
        .zh_TW = "安裝日期",
    },
    .initOptions = (void*) ffInitInstallDateOptions,
    .destroyOptions = (void*) ffDestroyInstallDateOptions,
    .parseJsonObject = (void*) ffParseInstallDateJsonObject,
    .printModule = (void*) ffPrintInstallDate,
    .generateJsonResult = (void*) ffGenerateInstallDateJsonResult,
    .generateJsonConfig = (void*) ffGenerateInstallDateJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]) {
        { "Years since install", "years" },
        { "Days of year since install", "days-of-year" },
        { "Years fraction since install", "years-fraction" },
        { "Install date in short format", "install-date" },
        { "Install date in full format", "install-date-full" },
        { "Detection source path", "source" },
    })),
    .defaultOrder = 12,
};
