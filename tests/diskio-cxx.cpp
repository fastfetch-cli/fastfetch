extern "C" {
#include "fastfetch.h"
#include "common/commandoption.h"
#include "common/jsonconfig.h"
#include "detection/diskio/diskio.h"
#include "modules/diskio/diskio.h"
}

static bool expectedTotal;
static bool textMode;
static bool detectionError;
static bool wrongOptions;
static unsigned prepareCount;
static unsigned detectCount;

static void checkOptions(const FFDiskIOOptions* options) {
    if (!ffStrbufEqualS(&options->namePrefix, "Test") ||
        options->waitTime != 1 || options->detectTotal != expectedTotal ||
        !ffStrbufEqualS(&options->moduleArgs.outputFormat, "{name}|{bytes-read}|{bytes-written}"))
        wrongOptions = true;
}

extern "C" void __wrap_ffPrepareDiskIO(FFDiskIOOptions* options) {
    checkOptions(options);
    ++prepareCount;
}

extern "C" const char* __wrap_ffDetectDiskIO(FFlist* result, FFDiskIOOptions* options) {
    checkOptions(options);
    ++detectCount;
    if (detectionError)
        return "DiskIO test error";
    FFDiskIOResult* disk = FF_LIST_ADD(FFDiskIOResult, *result);
    disk->name = ffStrbufCreateStatic("Test disk");
    disk->devPath = ffStrbufCreateStatic("test-path");
    disk->bytesRead = 123;
    disk->bytesWritten = 456;
    disk->readCount = 7;
    disk->writeCount = 8;
    if (textMode) {
        disk = FF_LIST_ADD(FFDiskIOResult, *result);
        disk->name = ffStrbufCreateStatic("Alpha disk");
        disk->devPath = ffStrbufCreateStatic("alpha-path");
        disk->bytesRead = 12;
        disk->bytesWritten = 34;
        disk->readCount = 5;
        disk->writeCount = 6;
    }
    return nullptr;
}

struct TestData {
    FFdata value{};
    TestData() {
        ffStrbufInit(&value.structure);
        ffStrbufInit(&value.structureDisabled);
        value.resultDoc = yyjson_mut_doc_new(nullptr);
        if (value.resultDoc)
            yyjson_mut_doc_set_root(value.resultDoc, yyjson_mut_arr(value.resultDoc));
    }
    ~TestData() {
        ffStrbufDestroy(&value.structure);
        ffStrbufDestroy(&value.structureDisabled);
        yyjson_doc_free(value.configDoc);
        yyjson_mut_doc_free(value.resultDoc);
    }
};

struct Options {
    alignas(uint64_t) uint8_t storage[FF_OPTION_MAX_SIZE];
    Options() { ffDiskIOModuleInfo.initOptions(storage); }
    ~Options() { ffDiskIOModuleInfo.destroyOptions(storage); }
};

int main(int argc, char** argv) {
    textMode = argc > 1 && strcmp(argv[1], "text") == 0;
    bool structure = textMode || (argc > 1 && strcmp(argv[1], "structure") == 0);
    expectedTotal = argc > 2 && strcmp(argv[2], "total") == 0;
    detectionError = argc > 2 && strcmp(argv[2], "error") == 0;
    const char* config = expectedTotal
        ? R"({"modules":[{"type":"DiskIO","namePrefix":"Test","waitTime":0,"detectTotal":true,"format":"{name}|{bytes-read}|{bytes-written}"},{"type":"DiskIO","namePrefix":"Test","waitTime":0,"detectTotal":true,"format":"{name}|{bytes-read}|{bytes-written}"}]})"
        : R"({"modules":[{"type":"DiskIO","namePrefix":"Test","waitTime":0,"detectTotal":false,"format":"{name}|{bytes-read}|{bytes-written}"},{"type":"DiskIO","namePrefix":"Test","waitTime":0,"detectTotal":false,"format":"{name}|{bytes-read}|{bytes-written}"}]})";
    TestData data;
    data.value.configDoc = yyjson_read(config, strlen(config), 0);
    if (!data.value.configDoc || !data.value.resultDoc || !yyjson_mut_doc_get_root(data.value.resultDoc)) {
        fputs("Failed to create DiskIO test documents\n", stderr);
        return 1;
    }
    instance.config.display.stat = -1;
    instance.config.display.pipe = true;
    instance.config.display.keyType = FF_MODULE_KEY_TYPE_NONE;

    Options options;
    yyjson_val* modules = yyjson_obj_get(yyjson_doc_get_root(data.value.configDoc), "modules");
    ffDiskIOModuleInfo.parseJsonObject(options.storage, yyjson_arr_get(modules, 0));
    yyjson_mut_val* generated = yyjson_mut_obj(data.value.resultDoc);
    if (!generated) {
        fputs("Failed to create DiskIO configuration result\n", stderr);
        return 1;
    }
    ffDiskIOModuleInfo.generateJsonConfig(options.storage, data.value.resultDoc, generated);
    const char* prefix = yyjson_mut_get_str(yyjson_mut_obj_get(generated, "namePrefix"));
    yyjson_mut_val* total = yyjson_mut_obj_get(generated, "detectTotal");
    if (!prefix || strcmp(prefix, "Test") != 0 || !yyjson_mut_is_bool(total) ||
        yyjson_mut_get_bool(total) != expectedTotal ||
        yyjson_mut_get_uint(yyjson_mut_obj_get(generated, "waitTime")) != 1) {
        fputs("Incorrect generated DiskIO configuration\n", stderr);
        return 1;
    }

    if (structure) {
        ffStrbufSetS(&data.value.structure, textMode ? "DiskIO" : "DiskIO:DiskIO");
        if (textMode) {
            yyjson_mut_doc_free(data.value.resultDoc);
            data.value.resultDoc = nullptr;
        }
        ffPrepareCommandOption(&data.value);
        ffPrintCommandOption(&data.value);
    } else {
        ffPrintJsonConfig(&data.value, true);
        ffPrintJsonConfig(&data.value, false);
    }
    if (textMode) {
        if (wrongOptions || prepareCount != 1 || detectCount != 1) {
            fputs("DiskIO text prepare and detection options differ\n", stderr);
            return 1;
        }
        return 0;
    }
    yyjson_mut_val* output = yyjson_mut_doc_get_root(data.value.resultDoc);
    if (wrongOptions || prepareCount != 2 || detectCount != 2 || yyjson_mut_arr_size(output) != 2) {
        fputs("DiskIO prepare and detection options or call counts differ\n", stderr);
        return 1;
    }
    for (size_t i = 0; i < 2; ++i) {
        yyjson_mut_val* module = yyjson_mut_arr_get(output, i);
        if (detectionError) {
            const char* error = yyjson_mut_get_str(yyjson_mut_obj_get(module, "error"));
            if (!error || strcmp(error, "DiskIO test error") != 0) {
                fputs("Incorrect DiskIO JSON error\n", stderr);
                return 1;
            }
            continue;
        }
        yyjson_mut_val* result = yyjson_mut_obj_get(module, "result");
        yyjson_mut_val* disk = yyjson_mut_arr_get(result, 0);
        if (yyjson_mut_arr_size(result) != 1 ||
            yyjson_mut_get_uint(yyjson_mut_obj_get(disk, "bytesRead")) != 123 ||
            yyjson_mut_get_uint(yyjson_mut_obj_get(disk, "bytesWritten")) != 456) {
            fputs("Incorrect DiskIO JSON result\n", stderr);
            return 1;
        }
    }
    return 0;
}
