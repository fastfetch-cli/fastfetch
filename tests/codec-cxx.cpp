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

int main(int argc, char** argv) {
    bool testAllocationFailure = argc > 1 && strcmp(argv[1], "--fail-allocation") == 0;
    instance.config.display.pipe = true;
    instance.config.display.keyType = FF_MODULE_KEY_TYPE_NONE;
    instance.config.display.showErrors = true;

    FFCodecOptions options;
    ffCodecModuleInfo.initOptions(&options);
    options.splitGPU = true;
    if (testAllocationFailure)
        options.showType = FF_CODEC_SHOW_TYPE_ENCODER;
    ffStrbufSetS(&options.moduleArgs.outputFormat, "{?types}{types}{?}{/types}empty{/}|{direction}|{gpu}|{platform-api}");
    failListAllocation = testAllocationFailure;
    bool success = ffCodecModuleInfo.printModule(&options);
    ffCodecModuleInfo.destroyOptions(&options);
    return testAllocationFailure ? (listAllocationFailed && !success ? 0 : 1) : (success ? 0 : 1);
}
