#include "gpu.h"
#include "common/apple/cf_helpers.h"
#include "common/apple/smc_temps.h"
#include "common/debug.h"

#include <IOKit/graphics/IOGraphicsLib.h>

const char* ffGpuDetectMetal(FFlist* gpus);
const char* ffGpuDetectDriverVersion(FFlist* gpus);

static double detectGpuTemp(const FFstrbuf* gpuName) {
    double result = 0;
    const char* error = nullptr;

    if (ffStrbufStartsWithS(gpuName, "Apple M")) {
        switch (strtol(gpuName->chars + strlen("Apple M"), nullptr, 10)) {
            case 0:
                error = "Invalid Apple Silicon GPU";
                break;
            case 1:
                error = ffDetectSmcTemps(FF_TEMP_GPU_M1X, &result);
                break;
            case 2:
                error = ffDetectSmcTemps(FF_TEMP_GPU_M2X, &result);
                break;
            case 3:
                error = ffDetectSmcTemps(FF_TEMP_GPU_M3X, &result);
                break;
            case 4:
                error = ffDetectSmcTemps(FF_TEMP_GPU_M4X, &result);
                break;
            case 5:
                error = ffDetectSmcTemps(FF_TEMP_GPU_M5X, &result);
                break;
            case 6:
                error = ffDetectSmcTemps(FF_TEMP_GPU_M6X, &result);
                break;
            default:
                error = "Unsupported Apple Silicon GPU";
                break;
        }
    } else if (ffStrbufStartsWithS(gpuName, "Intel")) {
        error = ffDetectSmcTemps(FF_TEMP_GPU_INTEL, &result);
    } else if (ffStrbufStartsWithS(gpuName, "Radeon") || ffStrbufStartsWithS(gpuName, "AMD")) {
        error = ffDetectSmcTemps(FF_TEMP_GPU_AMD, &result);
    } else {
        error = ffDetectSmcTemps(FF_TEMP_GPU_UNKNOWN, &result);
    }

    if (error) {
        return FF_GPU_TEMP_UNSET;
    }

    return result;
}

#ifdef __aarch64__
    #include <IOKit/IOKitLib.h>

static const char* detectFrequency(FFGPUResult* gpu) {
    // https://github.com/giampaolo/psutil/pull/2222/files

    // On Apple M6 (t8152), "voltage-states9-sram" moved from "pmgr" to "pmgr-child@700000",
    // which is not a child of "pmgr". Enumerate AppleARMIODevice services to handle both layouts.
    FF_IOOBJECT_AUTO_RELEASE io_iterator_t iterator = IO_OBJECT_NULL;
    if (IOServiceGetMatchingServices(MACH_PORT_NULL, IOServiceMatching("AppleARMIODevice"), &iterator) != kIOReturnSuccess) {
        FF_DEBUG("IOServiceGetMatchingServices(AppleARMIODevice) failed");
        return "IOServiceGetMatchingServices(AppleARMIODevice) failed";
    }

    FF_CFTYPE_AUTO_RELEASE CFDataRef freqProperty = nullptr;
    io_registry_entry_t entryDevice;
    while ((entryDevice = IOIteratorNext(iterator)) != IO_OBJECT_NULL) {
        CFTypeRef property = IORegistryEntryCreateCFProperty(entryDevice, CFSTR("voltage-states9-sram"), kCFAllocatorDefault, kNilOptions);
        IOObjectRelease(entryDevice);
        if (property == nullptr) {
            continue;
        }
        if (CFGetTypeID(property) != CFDataGetTypeID()) {
            CFRelease(property);
            continue;
        }
        freqProperty = (CFDataRef) property;
        break;
    }
    if (freqProperty == nullptr) {
        FF_DEBUG("\"voltage-states9-sram\" in AppleARMIODevice is not found");
        return "\"voltage-states9-sram\" in AppleARMIODevice is not found";
    }

    // voltage-states9-sram stores supported <frequency / voltage> pairs of gpu from the lowest to the highest
    CFIndex propLength = CFDataGetLength(freqProperty);
    if (propLength == 0 || propLength % (CFIndex) (sizeof(uint32_t) * 2) != 0) {
        FF_DEBUG("Invalid \"voltage-states9-sram\" length");
        return "Invalid \"voltage-states9-sram\" length";
    }

    uint32_t* pStart = (uint32_t*) CFDataGetBytePtr(freqProperty);
    uint32_t pMax = *pStart;
    for (CFIndex i = 2; i < propLength / (CFIndex) sizeof(uint32_t) && pStart[i] > 0; i += 2 /* skip voltage */) {
        pMax = pMax > pStart[i] ? pMax : pStart[i];
    }

    if (pMax > 0) {
        // While this is not necessary for now (seems), we add this logic just in case. See cpu_apple.c
        if (pMax > 100000000) { // Assume that pMax is in Hz
            gpu->frequency = pMax / 1000 / 1000;
        } else { // Assume that pMax is in kHz
            gpu->frequency = pMax / 1000;
        }
    }

    return nullptr;
}
#endif

const char* ffDetectGPUImpl(const FFGPUOptions* options, FFlist* gpus) {
    FF_IOOBJECT_AUTO_RELEASE io_iterator_t iterator = IO_OBJECT_NULL;
    {
        CFMutableDictionaryRef matches = IOServiceMatching(kIOAcceleratorClassName);
        CFDictionaryAddValue(matches, CFSTR("IOMatchCategory"), CFSTR(kIOAcceleratorClassName));
        if (IOServiceGetMatchingServices(MACH_PORT_NULL, matches, &iterator) != kIOReturnSuccess) {
            FF_DEBUG("IOServiceGetMatchingServices() failed");
            return "IOServiceGetMatchingServices() failed";
        }
    }

    io_registry_entry_t registryEntry;
    while ((registryEntry = IOIteratorNext(iterator)) != IO_OBJECT_NULL) {
        CFMutableDictionaryRef properties;
        if (IORegistryEntryCreateCFProperties(registryEntry, &properties, kCFAllocatorDefault, kNilOptions) != kIOReturnSuccess) {
            IOObjectRelease(registryEntry);
            continue;
        }

        FFGPUResult* gpu = FF_LIST_ADD(FFGPUResult, *gpus);
        gpu->index = FF_GPU_INDEX_UNSET;
        ffStrbufInit(&gpu->memoryType);
        gpu->dedicated.total = gpu->dedicated.used = gpu->shared.total = gpu->shared.used = FF_GPU_VMEM_SIZE_UNSET;
        gpu->type = FF_GPU_TYPE_UNKNOWN;
        gpu->frequency = FF_GPU_FREQUENCY_UNSET;
        gpu->pcieSpeed = FF_GPU_PCIE_SPEED_UNSET;
        IORegistryEntryGetRegistryEntryID(registryEntry, &gpu->deviceId);
        ffStrbufInitStatic(&gpu->platformApi, "IOKit");

        ffStrbufInit(&gpu->driver); // Ok for both Apple and Intel
        ffCfDictGetString(properties, CFSTR("CFBundleIdentifier"), &gpu->driver);

        if (ffCfDictGetInt(properties, CFSTR("gpu-core-count"), &gpu->coreCount) != nullptr) { // For Apple
            gpu->coreCount = FF_GPU_CORE_COUNT_UNSET;
        }

        gpu->coreUsage = FF_GPU_CORE_USAGE_UNSET;
        CFDictionaryRef perfStatistics = nullptr;
        uint64_t vramUsed = 0, vramTotal = 0;
        if (ffCfDictGetDict(properties, CFSTR("PerformanceStatistics"), &perfStatistics) == nullptr) {
            int64_t utilization;
            if (ffCfDictGetInt64(perfStatistics, CFSTR("Device Utilization %"), &utilization) == nullptr) {
                gpu->coreUsage = (double) utilization;
            } else if (ffCfDictGetInt64(perfStatistics, CFSTR("GPU Core Utilization"), &utilization) == nullptr) {
                gpu->coreUsage = (double) utilization / 10000000.; // Nvidia?
            }

            if (ffCfDictGetInt64(perfStatistics, CFSTR("Alloc system memory"), (int64_t*) &vramTotal) == nullptr) {
                if (ffCfDictGetInt64(perfStatistics, CFSTR("In use system memory"), (int64_t*) &vramUsed) != nullptr) {
                    vramTotal = 0;
                }
            } else if (ffCfDictGetInt64(perfStatistics, CFSTR("vramFreeBytes"), (int64_t*) &vramTotal) == nullptr) {
                if (ffCfDictGetInt64(perfStatistics, CFSTR("vramUsedBytes"), (int64_t*) &vramUsed) == nullptr) {
                    vramTotal += vramUsed;
                } else {
                    vramTotal = 0;
                }
            }
        }

        ffStrbufInit(&gpu->name);
        // IOAccelerator returns model / vendor-id properties for Apple Silicon, but not for Intel Iris GPUs.
        // Still needs testing for AMD's
        if (ffCfDictGetString(properties, CFSTR("model"), &gpu->name) != nullptr) {
            CFRelease(properties);
            properties = nullptr;

            FF_IOOBJECT_AUTO_RELEASE io_registry_entry_t parentEntry = 0;
            if (IORegistryEntryGetParentEntry(registryEntry, kIOServicePlane, &parentEntry) != kIOReturnSuccess ||
                IORegistryEntryCreateCFProperties(parentEntry, &properties, kCFAllocatorDefault, kNilOptions) != kIOReturnSuccess) {
                IOObjectRelease(registryEntry);
                continue;
            }
            ffCfDictGetString(properties, CFSTR("model"), &gpu->name);
        }

        ffStrbufInit(&gpu->vendor);
        int vendorId;
        if (ffCfDictGetInt(properties, CFSTR("vendor-id"), &vendorId) == nullptr) {
            const char* vendorStr = ffGPUGetVendorString((unsigned) vendorId);
            ffStrbufAppendS(&gpu->vendor, vendorStr);
            if (vendorStr == FF_GPU_VENDOR_NAME_APPLE || vendorStr == FF_GPU_VENDOR_NAME_INTEL) {
                gpu->type = FF_GPU_TYPE_INTEGRATED;
            } else if (vendorStr == FF_GPU_VENDOR_NAME_NVIDIA || vendorStr == FF_GPU_VENDOR_NAME_AMD) {
                gpu->type = FF_GPU_TYPE_DISCRETE;
            }

#ifdef __aarch64__
            if (vendorStr == FF_GPU_VENDOR_NAME_APPLE) {
                detectFrequency(gpu);
            }
#endif

            if (gpu->type == FF_GPU_TYPE_INTEGRATED) {
                gpu->shared.total = vramTotal;
                gpu->shared.used = vramUsed;
            } else if (gpu->type == FF_GPU_TYPE_DISCRETE) {
                gpu->dedicated.total = vramTotal;
                gpu->dedicated.used = vramUsed;
            }
        }

        gpu->temperature = options->temp ? detectGpuTemp(&gpu->name) : FF_GPU_TEMP_UNSET;

        CFRelease(properties);
        IOObjectRelease(registryEntry);
    }

    ffGpuDetectMetal(gpus);
    if (instance.config.general.detectVersion) {
        ffGpuDetectDriverVersion(gpus);
    }
    return nullptr;
}
