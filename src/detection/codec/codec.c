#include "codec.h"
#include "common/debug.h"

const char* ffDetectCodec(FFCodecOptions* options, FFlist* result /*list of FFCodecResult*/) {
    FF_DEBUG("Codec API: %u", (unsigned) options->api);

    if (options->api == FF_CODEC_API_VULKAN) {
#ifdef FF_HAVE_VULKAN
        return ffDetectCodecVulkan(options, result);
#else
        FF_UNUSED(options, result);
        return "Fastfetch was built without Vulkan support";
#endif
    }

    return ffDetectCodecNative(options, result);
}
