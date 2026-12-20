#include "cpu.h"
#include "common/debug.h"
#include "common/sysctl.h"
#include "common/strutil.h"

#include <TargetConditionals.h>

#if TARGET_OS_OSX
    #include "common/apple/smc_temps.h"
#else
    #include "common/apple/mobilegestalt.h"
#endif

#if TARGET_OS_OSX
static double detectCpuTemp(const FFCPUOptions* options, const FFstrbuf* cpuName) {
    double result = 0;

    const char* error = nullptr;

    if (options->tempSensor.length) {
        error = ffDetectSmcSpecificTemp(options->tempSensor.chars, &result);
    } else {
        if (ffStrbufStartsWithS(cpuName, "Apple M")) {
            switch (strtol(cpuName->chars + strlen("Apple M"), nullptr, 10)) {
                case 1:
                    error = ffDetectSmcTemps(FF_TEMP_CPU_M1X, &result);
                    break;
                case 2:
                    error = ffDetectSmcTemps(FF_TEMP_CPU_M2X, &result);
                    break;
                case 3:
                    error = ffDetectSmcTemps(FF_TEMP_CPU_M3X, &result);
                    break;
                case 4:
                    error = ffDetectSmcTemps(FF_TEMP_CPU_M4X, &result);
                    break;
                case 5:
                    error = ffDetectSmcTemps(FF_TEMP_CPU_M5X, &result);
                    break;
                case 6:
                    error = ffDetectSmcTemps(FF_TEMP_CPU_M6X, &result);
                    break;
                default:
                    error = "Unsupported Apple Silicon CPU";
            }
        } else { // PPC?
            error = ffDetectSmcTemps(FF_TEMP_CPU_X64, &result);
        }
    }

    if (error) {
        return FF_CPU_TEMP_UNSET;
    }

    return result;
}
#endif // TARGET_OS_OSX

#if !TARGET_OS_OSX
static void detectName(FFCPUResult* cpu) {
    // machdep.cpu.brand_string is "Apple processor" on every A-series SoC; the chip id names it
    int64_t chipId;
    const char* error = ffMGGetInt64(CFSTR("ChipID"), &chipId);
    if (error) {
        FF_DEBUG("MGCopyAnswer(ChipID) failed: %s", error);
        return;
    }

    const char* name = ffCPUAppleChipIdToName((uint32_t) chipId);
    if (name) {
        ffStrbufSetStatic(&cpu->name, name);
    } else {
        FF_DEBUG("Unknown chip id 0x%llx", (unsigned long long) chipId);
    }
}
#endif

#if TARGET_OS_OSX
#ifdef __aarch64__
    #include "common/apple/cf_helpers.h"

    #include <IOKit/IOKitLib.h>

static const char* detectFrequency(FFCPUResult* cpu) {
    // https://github.com/giampaolo/psutil/pull/2222/files

    // On Apple M6 (t8152), "voltage-states5-sram" moved from "pmgr" to "pmgr-child@700000",
    // which is not a child of "pmgr". Enumerate AppleARMIODevice services to handle both layouts.
    FF_IOOBJECT_AUTO_RELEASE io_iterator_t iterator = IO_OBJECT_NULL;
    if (IOServiceGetMatchingServices(MACH_PORT_NULL, IOServiceMatching("AppleARMIODevice"), &iterator) != kIOReturnSuccess) {
        FF_DEBUG("IOServiceGetMatchingServices(AppleARMIODevice) failed");
        return "IOServiceGetMatchingServices(AppleARMIODevice) failed";
    }

    FF_CFTYPE_AUTO_RELEASE CFDataRef freqProperty = nullptr;
    io_registry_entry_t entryDevice;
    while ((entryDevice = IOIteratorNext(iterator)) != IO_OBJECT_NULL) {
        CFTypeRef property = IORegistryEntryCreateCFProperty(entryDevice, CFSTR("voltage-states5-sram"), kCFAllocatorDefault, kNilOptions);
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
        FF_DEBUG("\"voltage-states5-sram\" in AppleARMIODevice is not found");
        return "\"voltage-states5-sram\" in AppleARMIODevice is not found";
    }

    // voltage-states5-sram stores supported <frequency / voltage> pairs of pcores from the lowest to the highest
    // voltage-states1-sram stores ecores'
    CFIndex propLength = CFDataGetLength(freqProperty);
    if (propLength == 0 || propLength % (CFIndex) (sizeof(uint32_t) * 2) != 0) {
        FF_DEBUG("Invalid \"voltage-states5-sram\" length");
        return "Invalid \"voltage-states5-sram\" length";
    }

    uint32_t* pStart = (uint32_t*) CFDataGetBytePtr(freqProperty);
    uint32_t pMax = *pStart;
    for (CFIndex i = 2; i < propLength / (CFIndex) sizeof(uint32_t) && pStart[i] > 0; i += 2 /* skip voltage */) {
        pMax = pMax > pStart[i] ? pMax : pStart[i];
    }

    if (pMax > 0) {
        if (pMax > 100000000) { // Assume that pMax is in Hz, M1~M3
            cpu->frequencyMax = pMax / 1000 / 1000;
        } else { // Assume that pMax is in kHz, M4 and later (#1394)
            cpu->frequencyMax = pMax / 1000;
        }
    }

    return nullptr;
}
#else
static const char* detectFrequency(FFCPUResult* cpu) {
    cpu->frequencyBase = (uint32_t) (ffSysctlGetInt64("hw.cpufrequency", 0) / 1000 / 1000);
    cpu->frequencyMax = (uint32_t) (ffSysctlGetInt64("hw.cpufrequency_max", 0) / 1000 / 1000);
    if (cpu->frequencyBase == 0) {
        unsigned current = 0;
        size_t size = sizeof(current);
        if (sysctl((int[]) { CTL_HW, HW_CPU_FREQ }, 2, &current, &size, nullptr, 0) == 0) {
            cpu->frequencyBase = (uint32_t) (current / 1000 / 1000);
        }
    }
    return nullptr;
}
#endif
#endif // TARGET_OS_OSX

static const char* detectCoreCount(FFCPUResult* cpu) {
    uint32_t nPerfLevels = (uint32_t) ffSysctlGetInt("hw.nperflevels", 0);
    if (nPerfLevels <= 0) {
        FF_DEBUG("sysctl(hw.nperflevels) failed");
        return "sysctl(hw.nperflevels) failed";
    }

    char sysctlKey[] = "hw.perflevelN.logicalcpu";
    if (nPerfLevels > ARRAY_SIZE(cpu->coreTypes)) {
        nPerfLevels = ARRAY_SIZE(cpu->coreTypes);
    }
    for (uint32_t i = 0; i < nPerfLevels; ++i) {
        sysctlKey[strlen("hw.perflevel")] = (char) ('0' + i);
        cpu->coreTypes[i] = (FFCPUCore) {
            .freq = nPerfLevels - i,
            .count = (uint32_t) ffSysctlGetInt(sysctlKey, 0),
        };
    }
    return nullptr;
}

const char* ffDetectCPUImpl(const FFCPUOptions* options, FFCPUResult* cpu) {
#if !TARGET_OS_OSX
    detectName(cpu);
#endif
    if (cpu->name.length == 0) {
        const char* error = ffSysctlGetString("machdep.cpu.brand_string", &cpu->name);
        if (error != nullptr) {
            FF_DEBUG("sysctlbyname(machdep.cpu.brand_string) failed: %s", error);
            return "sysctlbyname(machdep.cpu.brand_string) failed";
        }
    }

#if TARGET_OS_OSX
    ffSysctlGetString("machdep.cpu.vendor", &cpu->vendor);
    if (cpu->vendor.length == 0 && ffStrbufStartsWithS(&cpu->name, "Apple ")) {
        ffStrbufAppendS(&cpu->vendor, "Apple");
    }
#else
    ffStrbufSetStatic(&cpu->vendor, "Apple");
#endif
    cpu->packages = (uint16_t) ffSysctlGetInt("hw.packages", 1);

    cpu->coresPhysical = (uint16_t) ffSysctlGetInt("hw.physicalcpu_max", 1);
    if (cpu->coresPhysical == 1) {
        cpu->coresPhysical = (uint16_t) ffSysctlGetInt("hw.physicalcpu", 1);
    }

    cpu->coresLogical = (uint16_t) ffSysctlGetInt("hw.logicalcpu_max", 1);
    if (cpu->coresLogical == 1) {
        cpu->coresLogical = (uint16_t) ffSysctlGetInt("hw.ncpu", 1);
    }

    cpu->coresOnline = (uint16_t) ffSysctlGetInt("hw.logicalcpu", 1);
    if (cpu->coresOnline == 1) {
        cpu->coresOnline = (uint16_t) ffSysctlGetInt("hw.activecpu", 1);
    }

    ffCPUDetectByCpuid(cpu);
#if TARGET_OS_OSX
    detectFrequency(cpu);
    if (options->showPeCoreCount) {
        detectCoreCount(cpu);
    }

    cpu->temperature = options->temp ? detectCpuTemp(options, &cpu->name) : FF_CPU_TEMP_UNSET;
#else
    if (options->showPeCoreCount) {
        detectCoreCount(cpu);
    }

    // No frequency: the pmgr voltage-state tables macOS reads it from use a different, undocumented
    // encoding on A-series SoCs. No temperature either: there is no SMC.
    cpu->temperature = FF_CPU_TEMP_UNSET;
#endif

    return nullptr;
}
