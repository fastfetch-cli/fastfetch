#include "common/frequency.h"
#include "common/printing.h"
#include "common/jsonconfig.h"
#include "detection/npu/npu.h"
#include "modules/npu/npu.h"

static void printDevice(FFNpuOptions* options, const FFNpuDevice* device, uint8_t index) {
    FF_STRBUF_AUTO_DESTROY frequency = ffStrbufCreate();
    ffFreqAppendNum(device->frequency, &frequency);

    if (options->moduleArgs.outputFormat.length == 0) {
        ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(Npu), index, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);

        FF_STRBUF_AUTO_DESTROY output = ffStrbufCreate();
        ffStrbufAppend(&output, &device->name);
        if (device->coreCount > 0 || frequency.length) {
            ffStrbufAppendS(&output, " (");
            bool needSpace = false;
            if (device->coreCount > 0) {
                ffStrbufAppendF(&output, "%u core%s", device->coreCount, device->coreCount > 1 ? "s" : "");
                needSpace = true;
            }
            if (frequency.length) {
                if (needSpace) ffStrbufAppendS(&output, ", ");
                ffStrbufAppend(&output, &frequency);
            }
            ffStrbufAppendC(&output, ')');
        }
        ffStrbufPutTo(&output, stdout);
    } else {
        FF_STRBUF_AUTO_DESTROY coreCount = ffStrbufCreate();
        if (device->coreCount > 0) ffStrbufAppendF(&coreCount, "%u", device->coreCount);
        FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(Npu), index, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, ((FFformatarg[]){
                                                                                                                         FF_ARG(device->name, "name"),
                                                                                                                         FF_ARG(frequency, "frequency"),
                                                                                                                         FF_ARG(coreCount, "core-count"),
                                                                                                                     }));
    }
}

bool ffPrintNpu(FFNpuOptions* options) {
    FF_LIST_AUTO_DESTROY devices = ffListCreate();
    const char* error = ffDetectNpu(&devices);

    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Npu), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        return false;
    }

    if (!devices.length) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Npu), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "No NPU detected");
        return false;
    }

    bool ret = true;
    uint8_t index = 0;
    FF_LIST_FOR_EACH (FFNpuDevice, device, devices) {
        ffStrbufTrimSpace(&device->name);
        printDevice(options, device, devices.length > 1 ? ++index : 0);
    }

    FF_LIST_FOR_EACH (FFNpuDevice, device, devices) {
        ffStrbufDestroy(&device->name);
    }
    return ret;
}

void ffParseNpuJsonObject(FFNpuOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Npu), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateNpuJsonConfig(FFNpuOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);
}

bool ffGenerateNpuJsonResult([[maybe_unused]] FFNpuOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FF_LIST_AUTO_DESTROY devices = ffListCreate();
    const char* error = ffDetectNpu(&devices);

    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_val* arr = yyjson_mut_obj_add_arr(doc, module, "result");
    FF_LIST_FOR_EACH (FFNpuDevice, device, devices) {
        yyjson_mut_val* obj = yyjson_mut_arr_add_obj(doc, arr);
        ffStrbufTrimSpace(&device->name);
        yyjson_mut_obj_add_strbuf(doc, obj, "name", &device->name);
        yyjson_mut_obj_add_uint(doc, obj, "frequency", device->frequency);
        yyjson_mut_obj_add_uint(doc, obj, "coreCount", device->coreCount);
    }

    FF_LIST_FOR_EACH (FFNpuDevice, device, devices) {
        ffStrbufDestroy(&device->name);
    }
    return true;
}

void ffInitNpuOptions(FFNpuOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "\uf0e7");
}

void ffDestroyNpuOptions(FFNpuOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

FFModuleBaseInfo ffNpuModuleInfo = {
    .name = "NPU",
    .description = "Print information about Neural Processing Units",
    .displayName = {
        .en = "NPU",
        .ar = "NPU",
        .cs = "NPU",
        .de = "NPU",
        .es = "NPU",
        .fi = "NPU",
        .fr = "NPU",
        .gl = "NPU",
        .he = "NPU",
        .id = "NPU",
        .it = "NPU",
        .ja = "NPU",
        .ko = "NPU",
        .pl = "NPU",
        .pt = "NPU",
        .ru = "NPU",
        .tr = "NPU",
        .uk = "NPU",
        .vi = "NPU",
        .zh_CN = "NPU",
        .zh_TW = "NPU",
    },
    .initOptions = (void*) ffInitNpuOptions,
    .destroyOptions = (void*) ffDestroyNpuOptions,
    .parseJsonObject = (void*) ffParseNpuJsonObject,
    .printModule = (void*) ffPrintNpu,
    .generateJsonResult = (void*) ffGenerateNpuJsonResult,
    .generateJsonConfig = (void*) ffGenerateNpuJsonConfig,
    .formatArgs = FF_FORMAT_ARG_LIST(((FFModuleFormatArg[]){
        { "NPU model name", "name" },
        { "Maximum frequency (e.g. 1200 MHz; empty when unavailable)", "frequency" },
        { "Core count (empty when unavailable)", "core-count" },
    })),
    .defaultOrder = 655,
};
