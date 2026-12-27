#include "common/printing.h"
#include "common/jsonconfig.h"
#include "common/strutil.h"
#include "modules/publicip/publicip.h"
#include "detection/publicip/publicip.h"

bool ffPrintPublicIp(FFPublicIPOptions* options) {
    FFPublicIpResult result;
    ffStrbufInit(&result.ip);
    ffStrbufInit(&result.location);
    const char* error = ffDetectPublicIp(options, &result);

    // Reject server-provided control characters and malformed UTF-8 before any terminal output.
    // The JSON result path intentionally keeps the raw response.
    bool unsafeOutput = error == nullptr && (
        !ffUtf8StrIsTerminalSafe(result.ip.chars, result.ip.length, false) ||
        !ffUtf8StrIsTerminalSafe(result.location.chars, result.location.length, false)
    );

    if (error || unsafeOutput) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(PublicIP), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT,
                     "%s", error ? error : "Invalid or non-printable characters in server response");
        ffStrbufDestroy(&result.ip);
        ffStrbufDestroy(&result.location);
        return false;
    }

    if (options->moduleArgs.outputFormat.length == 0) {
        ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(PublicIP), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);
        if (result.location.length) {
            printf("%s (%s)\n", result.ip.chars, result.location.chars);
        } else {
            ffStrbufPutTo(&result.ip, stdout);
        }
    } else {
        FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(PublicIP), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, ((FFformatarg[]) {
                                                                                                              FF_ARG(result.ip, "ip"),
                                                                                                              FF_ARG(result.location, "location"),
                                                                                                          }));
    }

    ffStrbufDestroy(&result.ip);
    ffStrbufDestroy(&result.location);

    return true;
}

void ffParsePublicIpJsonObject(FFPublicIPOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "url")) {
            ffStrbufSetJsonVal(&options->url, val);
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "timeout")) {
            if (!ffJsonConfigParseUInt32(val, &options->timeout, UINT32_MAX)) {
                ffPrintError(FF_MODULE_GET_DISPLAY_NAME(PublicIP), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Property 'timeout' must be a non-negative integer no greater than 4294967295");
            }
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "ipv6")) {
            options->ipv6 = yyjson_get_bool(val);
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(PublicIP), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGeneratePublicIpJsonConfig(FFPublicIPOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);

    yyjson_mut_obj_add_strbuf(doc, module, "url", &options->url);

    yyjson_mut_obj_add_uint(doc, module, "timeout", options->timeout);

    yyjson_mut_obj_add_bool(doc, module, "ipv6", options->ipv6);
}

bool ffGeneratePublicIpJsonResult(FFPublicIPOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FFPublicIpResult result;
    ffStrbufInit(&result.ip);
    ffStrbufInit(&result.location);
    const char* error = ffDetectPublicIp(options, &result);

    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_val* obj = yyjson_mut_obj_add_obj(doc, module, "result");
    yyjson_mut_obj_add_strbuf(doc, obj, "ip", &result.ip);
    yyjson_mut_obj_add_strbuf(doc, obj, "location", &result.location);

    ffStrbufDestroy(&result.ip);
    ffStrbufDestroy(&result.location);

    return true;
}

void ffInitPublicIpOptions(FFPublicIPOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰩠");

    ffStrbufInit(&options->url);
    options->timeout = 0;
    options->ipv6 = false;
}

void ffDestroyPublicIpOptions(FFPublicIPOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);

    ffStrbufDestroy(&options->url);
}

FFModuleBaseInfo ffPublicIPModuleInfo = {
    .name = "PublicIp",
    .description = "Print your public IP address and related information",
    .displayName = {
        .en = "Public IP",
        .ar = "عنوان IP العام",
        .cs = "Veřejná IP",
        .de = "Öffentliche IP",
        .es = "IP pública",
        .fi = "Julkinen IP",
        .fr = "IP publique",
        .gl = "IP pública",
        .he = "IP ציבורי",
        .id = "IP Publik",
        .it = "IP pubblica",
        .ja = "パブリックIP",
        .ko = "공용 IP",
        .pl = "Publiczne IP",
        .pt = "IP público",
        .ru = "Внешний IP",
        .tr = "Genel IP",
        .uk = "Публічна IP",
        .vi = "IP công khai",
        .zh_CN = "公网 IP",
        .zh_TW = "公網 IP",
    },
    .initOptions = (void*) ffInitPublicIpOptions,
    .destroyOptions = (void*) ffDestroyPublicIpOptions,
    .parseJsonObject = (void*) ffParsePublicIpJsonObject,
    .printModule = (void*) ffPrintPublicIp,
    .generateJsonResult = (void*) ffGeneratePublicIpJsonResult,
    .generateJsonConfig = (void*) ffGeneratePublicIpJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]) {
        { "Public IP address", "ip" },
        { "Location", "location" },
    })),
    .defaultOrder = 490,
};
