#include "gpu.h"
#include "common/apple/cf_helpers.h"
#include "common/apple/mobilegestalt.h"
#include "common/debug.h"
#include "detection/cpu/cpu.h"

const char* ffDetectGPUImpl([[maybe_unused]] const FFGPUOptions* options, FFlist* gpus) {
    // The GPU is part of the SoC and, as with the IOAccelerator `model` of Apple Silicon Macs, is
    // named after it. MTLCreateSystemDefaultDevice() would name it too, but returns nil for a
    // process started from a terminal or over SSH, so MobileGestalt supplies the name while the
    // IOGPU entry (AGXAccelerator*) supplies the core count, usage and driver.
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

    #if __has_include(<IOKit/IOKitLib.h>) // The tvOS SDK ships no IOKit
    FF_IOOBJECT_AUTO_RELEASE io_iterator_t iterator = IO_OBJECT_NULL;
    if (IOServiceGetMatchingServices(MACH_PORT_NULL, IOServiceMatching("IOGPU"), &iterator) == kIOReturnSuccess) {
        io_registry_entry_t entry;
        while ((entry = IOIteratorNext(iterator)) != IO_OBJECT_NULL) {
            [[maybe_unused]] FF_IOOBJECT_AUTO_RELEASE io_registry_entry_t autoRelease = entry;
            FF_CFTYPE_AUTO_RELEASE CFMutableDictionaryRef properties = nullptr;
            if (IORegistryEntryCreateCFProperties(entry, &properties, kCFAllocatorDefault, kNilOptions) != kIOReturnSuccess || !properties)
                continue;

            ffStrbufSetStatic(&gpu->platformApi, "IOKit");
            ffCfDictGetString(properties, CFSTR("MetalPluginName"), &gpu->driver);

            CFDictionaryRef config = nullptr;
            if (ffCfDictGetDict(properties, CFSTR("GPUConfigurationVariable"), &config) == nullptr) {
                int32_t coreCount;
                if (ffCfDictGetInt(config, CFSTR("num_cores"), &coreCount) == nullptr)
                    gpu->coreCount = coreCount;
            }

            CFDictionaryRef stats = nullptr;
            if (ffCfDictGetDict(properties, CFSTR("PerformanceStatistics"), &stats) == nullptr) {
                int64_t utilization;
                if (ffCfDictGetInt64(stats, CFSTR("Device Utilization %"), &utilization) == nullptr)
                    gpu->coreUsage = (double) utilization;

                int64_t vramUsed = 0, vramTotal = 0;
                if (ffCfDictGetInt64(stats, CFSTR("Alloc system memory"), &vramTotal) == nullptr) {
                    if (ffCfDictGetInt64(stats, CFSTR("In use system memory"), &vramUsed) != nullptr)
                        vramTotal = 0;
                    gpu->shared.total = (uint64_t) vramTotal;
                    gpu->shared.used = (uint64_t) vramUsed;
                }
            }
            break; // Only one GPU on iOS devices
        }
    }
    #endif

    return nullptr;
}
