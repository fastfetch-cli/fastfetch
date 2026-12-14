#include "npu.h"
#include "common/apple/cf_helpers.h"
#include "common/debug.h"

static uint32_t aneCoreCount(io_service_t service) {
    if (service == MACH_PORT_NULL) {
        return 0;
    }

    FF_CFTYPE_AUTO_RELEASE CFDictionaryRef props = (CFDictionaryRef) IORegistryEntryCreateCFProperty(
        service, CFSTR("DeviceProperties"), kCFAllocatorDefault, kNilOptions);
    if (props && CFGetTypeID(props) == CFDictionaryGetTypeID()) {
        int cores = 0;
        if (ffCfDictGetInt(props, CFSTR("ANEDevicePropertyNumANECores"), &cores) == nullptr && cores > 0) {
            FF_DEBUG("ANE cores from DeviceProperties.ANEDevicePropertyNumANECores: %d", cores);
            return (uint32_t) cores;
        }
        FF_DEBUG("DeviceProperties has no usable ANEDevicePropertyNumANECores");
    }

    FF_CFTYPE_AUTO_RELEASE CFNumberRef num = (CFNumberRef) IORegistryEntryCreateCFProperty(
        service, CFSTR("ANEDevicePropertyNumANECores"), kCFAllocatorDefault, kNilOptions);
    if (num) {
        int cores = 0;
        if (ffCfNumGetInt(num, &cores) == nullptr && cores > 0) {
            FF_DEBUG("ANE cores from ANEDevicePropertyNumANECores: %d", cores);
            return (uint32_t) cores;
        }
    }

    FF_CFTYPE_AUTO_RELEASE CFNumberRef numCores = (CFNumberRef) IORegistryEntryCreateCFProperty(
        service, CFSTR("num-cores"), kCFAllocatorDefault, kNilOptions);
    if (numCores) {
        int cores = 0;
        if (ffCfNumGetInt(numCores, &cores) == nullptr && cores > 0) {
            FF_DEBUG("ANE cores from num-cores: %d", cores);
            return (uint32_t) cores;
        }
    }

    FF_DEBUG("No ANE core-count property found on this service");
    return 0;
}

const char* ffDetectNpu(FFlist* devices) {
    io_service_t service = IOServiceGetMatchingService(MACH_PORT_NULL, IOServiceMatching("H11ANEIn"));
    if (service == MACH_PORT_NULL) {
        FF_DEBUG("No H11ANEIn service, falling back to IODeviceTree:/arm-io/ane");
        service = IORegistryEntryFromPath(MACH_PORT_NULL, "IODeviceTree:/arm-io/ane");
    } else {
        FF_DEBUG("Found H11ANEIn service");
    }

    if (service == MACH_PORT_NULL) {
        // Intel Macs and VMs without ANE passthrough.
        FF_DEBUG("No Apple Neural Engine found via IOKit");
        return nullptr;
    }

    FF_IOOBJECT_AUTO_RELEASE io_service_t serviceGuard = service;

    uint32_t cores = aneCoreCount(service);
    FFNpuDevice* device = FF_LIST_ADD(FFNpuDevice, *devices);
    ffStrbufInit(&device->name);
    device->frequency = 0; // ANE runs at a fixed clock and does not expose a frequency property.
    device->coreCount = cores;
    ffStrbufSetS(&device->name, "Apple Neural Engine");
    FF_DEBUG("Detected NPU: %s, %u cores", device->name.chars, device->coreCount);

    return nullptr;
}
