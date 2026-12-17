#include "gpu.h"
#include "common/apple/mobilegestalt.h"
#include "common/debug.h"
#include "detection/cpu/cpu.h"

const char* ffDetectGPUImpl([[maybe_unused]] const FFGPUOptions* options, FFlist* gpus) {
    // The GPU is part of the SoC and, as with the IOAccelerator `model` of Apple Silicon Macs, is
    // named after it. MTLCreateSystemDefaultDevice() would name it too, but returns nil for a
    // process started from a terminal or over SSH, and the IOAccelerator entry has neither a name
    // nor a core count on A-series SoCs.
    int64_t chipId;
    const char* error = ffMGGetInt64(CFSTR("ChipID"), &chipId);
    if (error) {
        FF_DEBUG("MGCopyAnswer(ChipID) failed: %s", error);
        return "MGCopyAnswer(ChipID) failed";
    }

    const char* name = ffCPUAppleChipIdToName((uint32_t) chipId);
    if (!name) {
        FF_DEBUG("Unknown chip id 0x%llx", (unsigned long long) chipId);
        return "Unknown chip id";
    }

    FFGPUResult* gpu = FF_LIST_ADD(FFGPUResult, *gpus);
    gpu->index = FF_GPU_INDEX_UNSET;
    gpu->type = FF_GPU_TYPE_INTEGRATED;
    ffStrbufInitStatic(&gpu->vendor, FF_GPU_VENDOR_NAME_APPLE);
    ffStrbufInitStatic(&gpu->name, name);
    ffStrbufInit(&gpu->driver);
    ffStrbufInitStatic(&gpu->platformApi, "MobileGestalt");
    ffStrbufInit(&gpu->memoryType);
    gpu->temperature = FF_GPU_TEMP_UNSET;
    gpu->coreUsage = FF_GPU_CORE_USAGE_UNSET;
    gpu->coreCount = FF_GPU_CORE_COUNT_UNSET;
    gpu->frequency = FF_GPU_FREQUENCY_UNSET;
    gpu->pcieSpeed = FF_GPU_PCIE_SPEED_UNSET;
    gpu->dedicated.total = gpu->dedicated.used = gpu->shared.total = gpu->shared.used = FF_GPU_VMEM_SIZE_UNSET;
    gpu->deviceId = (uint64_t) chipId;

    return nullptr;
}
