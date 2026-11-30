extern "C" {
#include "fastfetch.h"
#include "detection/codec/codec.h"
#include "modules/codec/codec.h"
}

static bool failListAllocation;
static bool listAllocationFailed;

extern "C" void* __real_malloc(size_t size);
extern "C" void* __wrap_malloc(size_t size) {
    if (failListAllocation && size == FF_LIST_DEFAULT_ALLOC * sizeof(FFstrbuf)) {
        failListAllocation = false;
        listAllocationFailed = true;
        return nullptr;
    }
    return __real_malloc(size);
}

extern "C" const char* __wrap_ffDetectCodec(FFCodecOptions*, FFlist* result) {
    FFCodecResult* item = FF_LIST_ADD(FFCodecResult, *result);
    item->gpu = ffStrbufCreateStatic("Test GPU");
    item->encoders = static_cast<FFCodecType>(FF_CODEC_TYPE_H264 | FF_CODEC_TYPE_HEVC);
    item->decoders = FF_CODEC_TYPE_NONE;
    item->platformApi = "Test API";
    return nullptr;
}

struct Options {
    alignas(uint64_t) uint8_t storage[FF_OPTION_MAX_SIZE];
    Options() { ffCodecModuleInfo.initOptions(storage); }
    ~Options() { ffCodecModuleInfo.destroyOptions(storage); }
};

struct MutableDoc {
    yyjson_mut_doc* doc = yyjson_mut_doc_new(nullptr);
    ~MutableDoc() { yyjson_mut_doc_free(doc); }
};

static bool equalJsonString(yyjson_mut_val* value, const char* expected) {
    const char* actual = yyjson_mut_get_str(value);
    return actual && strcmp(actual, expected) == 0;
}

int main(int argc, char** argv) {
    bool testAllocationFailure = argc > 1 && strcmp(argv[1], "--fail-allocation") == 0;
    instance.config.display.pipe = true;
    instance.config.display.keyType = FF_MODULE_KEY_TYPE_NONE;
    instance.config.display.showErrors = true;

    Options options;
    const char* json = testAllocationFailure
        ? R"({"splitGPU":true,"showType":"encoder","format":"{?types}{types}{?}{/types}empty{/}|{direction}|{gpu}|{platform-api}"})"
        : R"({"splitGPU":true,"format":"{?types}{types}{?}{/types}empty{/}|{direction}|{gpu}|{platform-api}"})";
    yyjson_doc* config = yyjson_read(json, strlen(json), 0);
    if (!config) {
        fputs("Failed to parse codec test configuration\n", stderr);
        return 1;
    }
    ffCodecModuleInfo.parseJsonObject(options.storage, yyjson_doc_get_root(config));
    yyjson_doc_free(config);

    MutableDoc doc;
    if (!doc.doc) {
        fputs("Failed to create codec test document\n", stderr);
        return 1;
    }
    yyjson_mut_val* configObj = yyjson_mut_obj(doc.doc);
    if (!configObj) {
        fputs("Failed to create codec test object\n", stderr);
        return 1;
    }
    ffCodecModuleInfo.generateJsonConfig(options.storage, doc.doc, configObj);
    if (!yyjson_mut_get_bool(yyjson_mut_obj_get(configObj, "splitGPU")) ||
        !equalJsonString(yyjson_mut_obj_get(configObj, "showType"), testAllocationFailure ? "encoder" : "both") ||
        !equalJsonString(yyjson_mut_obj_get(configObj, "format"), "{?types}{types}{?}{/types}empty{/}|{direction}|{gpu}|{platform-api}")) {
        fputs("Incorrect generated codec configuration\n", stderr);
        return 1;
    }
    yyjson_mut_val* resultObj = yyjson_mut_obj(doc.doc);
    if (!resultObj || !ffCodecModuleInfo.generateJsonResult(options.storage, doc.doc, resultObj)) {
        fputs("Failed to generate codec JSON result\n", stderr);
        return 1;
    }
    yyjson_mut_val* results = yyjson_mut_obj_get(resultObj, "result");
    yyjson_mut_val* first = yyjson_mut_arr_get(results, 0);
    yyjson_mut_val* encoders = yyjson_mut_obj_get(first, "encoders");
    if (yyjson_mut_arr_size(results) != 1 || yyjson_mut_arr_size(encoders) != 2 ||
        !equalJsonString(yyjson_mut_arr_get(encoders, 0), "H.264") ||
        !equalJsonString(yyjson_mut_arr_get(encoders, 1), "HEVC / H.265") ||
        !equalJsonString(yyjson_mut_obj_get(first, "gpu"), "Test GPU") ||
        yyjson_mut_arr_size(yyjson_mut_obj_get(first, "decoders")) != 0) {
        fputs("Incorrect codec JSON result\n", stderr);
        return 1;
    }
    failListAllocation = testAllocationFailure;
    bool success = ffCodecModuleInfo.printModule(options.storage);
    return testAllocationFailure ? (listAllocationFailed && !success ? 0 : 1) : (success ? 0 : 1);
}
