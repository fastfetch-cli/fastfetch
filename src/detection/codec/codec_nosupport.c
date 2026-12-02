#include "codec.h"

const char* ffDetectCodecNative([[maybe_unused]] FFCodecOptions* options, [[maybe_unused]] FFlist* result) {
    return "Not supported on this platform";
}
