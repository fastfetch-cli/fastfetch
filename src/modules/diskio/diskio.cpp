extern "C" {
#include "common/printing.h"
#include "common/jsonconfig.h"
#include "common/size.h"
#include "common/strutil.h"
#include "detection/diskio/diskio.h"
#include "modules/diskio/diskio.h"
}
#include "common/format.hpp"
#include "common/option.hpp"

static int sortDevices(const void* left, const void* right) {
    return ffStrbufComp(&static_cast<const FFDiskIOResult*>(left)->name, &static_cast<const FFDiskIOResult*>(right)->name);
}

static void formatKey(const FFDiskIOOptions* options, FFDiskIOResult* dev, uint32_t index, FFstrbuf* key) {
    if (options->moduleArgs.key.length == 0) {
        ffStrbufSetF(key, "%s (%s)", FF_MODULE_GET_DISPLAY_NAME(DiskIO), dev->name.length ? dev->name.chars : dev->devPath.chars);
    } else {
        ffStrbufClear(key);
        const FFformatarg args[] = {
            ffFormatArg(index, "index"),
            ffFormatArg(dev->name, "name"),
            ffFormatArg(dev->devPath, "dev-path"),
            ffFormatArg(options->moduleArgs.keyIcon, "icon"),
            ffFormatArg(FF_MODULE_GET_DISPLAY_NAME(DiskIO), "module-name"),
        };
        FF_PARSE_FORMAT_STRING_CHECKED(key, &options->moduleArgs.key, args);
    }
}

bool ffPrintDiskIO(FFDiskIOOptions* options) {
    FF_LIST_AUTO_DESTROY result = ffListCreate();
    const char* error = ffDetectDiskIO(&result, options);

    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(DiskIO), 0, &options->moduleArgs, FF_PRINT_TYPE_NO_CUSTOM_KEY, "%s", error);
        return false;
    }

    ffListSort(&result, sizeof(FFDiskIOResult), sortDevices);

    uint32_t index = 0;
    FF_STRBUF_AUTO_DESTROY key = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY buffer = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY buffer2 = ffStrbufCreate();

    FF_LIST_FOR_EACH (FFDiskIOResult, dev, result) {
        formatKey(options, dev, result.length == 1 ? 0 : index + 1, &key);
        ffStrbufClear(&buffer);

        if (options->moduleArgs.outputFormat.length == 0) {
            ffPrintLogoAndKey(key.chars, 0, &options->moduleArgs, FF_PRINT_TYPE_NO_CUSTOM_KEY);

            ffSizeAppendNum(dev->bytesRead, &buffer);
            if (!options->detectTotal) {
                ffStrbufAppendS(&buffer, "/s");
            }
            ffStrbufAppendS(&buffer, " (R) - ");

            ffSizeAppendNum(dev->bytesWritten, &buffer);
            if (!options->detectTotal) {
                ffStrbufAppendS(&buffer, "/s");
            }
            ffStrbufAppendS(&buffer, " (W)");
            ffStrbufPutTo(&buffer, stdout);
        } else {
            ffSizeAppendNum(dev->bytesRead, &buffer);
            if (!options->detectTotal) {
                ffStrbufAppendS(&buffer, "/s");
            }
            ffStrbufClear(&buffer2);
            ffSizeAppendNum(dev->bytesWritten, &buffer2);
            if (!options->detectTotal) {
                ffStrbufAppendS(&buffer2, "/s");
            }

            const FFformatarg args[] = {
                ffFormatArg(buffer, "size-read"),
                ffFormatArg(buffer2, "size-written"),
                ffFormatArg(dev->name, "name"),
                ffFormatArg(dev->devPath, "dev-path"),
                ffFormatArg(dev->bytesRead, "bytes-read"),
                ffFormatArg(dev->bytesWritten, "bytes-written"),
                ffFormatArg(dev->readCount, "read-count"),
                ffFormatArg(dev->writeCount, "write-count"),
            };
            FF_PRINT_FORMAT_CHECKED(key.chars, 0, &options->moduleArgs, FF_PRINT_TYPE_NO_CUSTOM_KEY, args);
        }
        ++index;
    }

    FF_LIST_FOR_EACH (FFDiskIOResult, dev, result) {
        ffStrbufDestroy(&dev->name);
        ffStrbufDestroy(&dev->devPath);
    }

    return true;
}

void ffParseDiskIOJsonObject(FFDiskIOOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "namePrefix")) {
            ffStrbufSetJsonVal(&options->namePrefix, val);
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "detectTotal")) {
            options->detectTotal = yyjson_get_bool(val);
            continue;
        }

        if (unsafe_yyjson_equals_str(key, "waitTime")) {
            if (!ffJsonConfigParseUInt32(val, &options->waitTime, UINT32_MAX)) {
                ffPrintError(FF_MODULE_GET_DISPLAY_NAME(DiskIO), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Property 'waitTime' must be a non-negative integer no greater than 4294967295");
                continue;
            }
            if (options->waitTime == 0) {
                options->waitTime = 1;
            }
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(DiskIO), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateDiskIOJsonConfig(FFDiskIOOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);

    yyjson_mut_obj_add_strbuf(doc, module, "namePrefix", &options->namePrefix);

    yyjson_mut_obj_add_bool(doc, module, "detectTotal", options->detectTotal);

    yyjson_mut_obj_add_uint(doc, module, "waitTime", options->waitTime);
}

bool ffGenerateDiskIOJsonResult(FFDiskIOOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    FF_LIST_AUTO_DESTROY result = ffListCreate();
    const char* error = ffDetectDiskIO(&result, options);

    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_val* arr = yyjson_mut_obj_add_arr(doc, module, "result");
    FF_LIST_FOR_EACH (FFDiskIOResult, dev, result) {
        yyjson_mut_val* obj = yyjson_mut_arr_add_obj(doc, arr);
        yyjson_mut_obj_add_strbuf(doc, obj, "name", &dev->name);
        yyjson_mut_obj_add_strbuf(doc, obj, "devPath", &dev->devPath);
        yyjson_mut_obj_add_uint(doc, obj, "bytesRead", dev->bytesRead);
        yyjson_mut_obj_add_uint(doc, obj, "bytesWritten", dev->bytesWritten);
        yyjson_mut_obj_add_uint(doc, obj, "readCount", dev->readCount);
        yyjson_mut_obj_add_uint(doc, obj, "writeCount", dev->writeCount);
    }

    FF_LIST_FOR_EACH (FFDiskIOResult, dev, result) {
        ffStrbufDestroy(&dev->name);
        ffStrbufDestroy(&dev->devPath);
    }

    return true;
}

void ffInitDiskIOOptions(FFDiskIOOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰓅");

    ffStrbufInit(&options->namePrefix);
    options->detectTotal = false;
    options->waitTime = 250;
}

void ffDestroyDiskIOOptions(FFDiskIOOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
    ffStrbufDestroy(&options->namePrefix);
}

class DiskIOModuleOptions final : public FFModuleOptions {
public:
    DiskIOModuleOptions() { ffInitDiskIOOptions(&options); }
    ~DiskIOModuleOptions() { ffDestroyDiskIOOptions(&options); }

    void prepare() override { ffPrepareDiskIO(&options); }
    void parseJsonObject(yyjson_val* module) override { ffParseDiskIOJsonObject(&options, module); }
    bool printModule() override { return ffPrintDiskIO(&options); }
    bool generateJsonResult(yyjson_mut_doc* doc, yyjson_mut_val* module) override {
        return ffGenerateDiskIOJsonResult(&options, doc, module);
    }
    void generateJsonConfig(yyjson_mut_doc* doc, yyjson_mut_val* module) override {
        ffGenerateDiskIOJsonConfig(&options, doc, module);
    }

private:
    FFDiskIOOptions options;
};

using DiskIOCallbacks = FFModuleOptionCallbacks<DiskIOModuleOptions>;

void ffPrepareDiskIOModule(void* storage) {
    DiskIOCallbacks::prepare(storage);
}

static FFModuleFormatArg diskIOFormatArgs[] = {
    { "Size of data read [per second] (formatted)", "size-read" },
    { "Size of data written [per second] (formatted)", "size-written" },
    { "Device name *", "name" },
    { "Device raw file path *", "dev-path" },
    { "Size of data read [per second] (in bytes)", "bytes-read" },
    { "Size of data written [per second] (in bytes)", "bytes-written" },
    { "Number of reads", "read-count" },
    { "Number of writes", "write-count" },
};

FFModuleBaseInfo ffDiskIOModuleInfo = {
    "DiskIO",
    "Print physical disk I/O throughput",
    {
        "Disk I/O",
        "إدخال/إخراج القرص",
        "Diskové I/O",
        "Festplatten I/O",
        "E/S del disco",
        "Levyn I/O",
        "Entrée/Sortie disque",
        "E/S do disco",
        "קלט/פלט דיסק",
        "I/O Disk",
        "I/O del disco",
        "ディスク I/O",
        "디스크 I/O",
        "Dysk I/O",
        "Disco I/O",
        "Дисковый I/O",
        "Disk G/Ç",
        "Диск В/В",
        "Đĩa I/O",
        "磁盘 I/O",
        "磁碟 I/O",
    },
    DiskIOCallbacks::init,
    DiskIOCallbacks::destroy,
    DiskIOCallbacks::parseJsonObject,
    DiskIOCallbacks::printModule,
    DiskIOCallbacks::generateJsonResult,
    DiskIOCallbacks::generateJsonConfig,
    {diskIOFormatArgs, ARRAY_SIZE(diskIOFormatArgs)},
    68,
};
