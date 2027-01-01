#include "gpu.h"

const char* ffDetectGPUImpl([[maybe_unused]] const FFGPUOptions* options, [[maybe_unused]] FFlist* gpus) {
    return "Not supported on this platform";
}
