#include "cpu.h"
#include "common/apple/mobilegestalt.h"
#include "common/debug.h"
#include "common/sysctl.h"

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
    detectName(cpu);
    if (cpu->name.length == 0) {
        const char* error = ffSysctlGetString("machdep.cpu.brand_string", &cpu->name);
        if (error != nullptr) {
            FF_DEBUG("sysctlbyname(machdep.cpu.brand_string) failed: %s", error);
            return "sysctlbyname(machdep.cpu.brand_string) failed";
        }
    }

    ffStrbufSetStatic(&cpu->vendor, "Apple");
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

    // No frequency: the pmgr voltage-state tables macOS reads it from use a different, undocumented
    // encoding on A-series SoCs, and reading them needs IOKit, which the tvOS SDK does not ship.
    // No temperature either: there is no SMC.

    if (options->showPeCoreCount) {
        detectCoreCount(cpu);
    }

    cpu->temperature = FF_CPU_TEMP_UNSET;

    return nullptr;
}
