#include "cpu.h"
#include "common/debug.h"

#include <errno.h>
#include <libperfstat.h>
#include <sys/systemcfg.h>

const char* ffDetectCPUImpl([[maybe_unused]] const FFCPUOptions* options, FFCPUResult* cpu) {
    perfstat_cpu_total_t cpuTotal;
    if (perfstat_cpu_total(nullptr, &cpuTotal, sizeof(cpuTotal), 1) != 1) {
        FF_DEBUG("perfstat_cpu_total() failed: %s", strerror(errno));
        return "perfstat_cpu_total() failed";
    }

    // PowerPC_POWER11
    ffStrbufSetNS(&cpu->name, (uint32_t) strnlen(cpuTotal.description, sizeof(cpuTotal.description)), cpuTotal.description);
    if (ffStrbufStartsWithS(&cpu->name, "PowerPC_")) {
        ffStrbufSubstrAfter(&cpu->name, (uint32_t) strlen("PowerPC_") - 1);
    }
    ffStrbufReplaceAllC(&cpu->name, '_', ' ');
    ffStrbufSetStatic(&cpu->vendor, "IBM");

    cpu->coresLogical = (uint16_t) cpuTotal.ncpus_cfg;
    cpu->coresOnline = (uint16_t) cpuTotal.ncpus;
    cpu->frequencyBase = (uint32_t) (cpuTotal.processorHZ / 1000000);

    // In a shared processor LPAR the cores seen by the OS are virtual processors
    perfstat_partition_total_t partition;
    if (perfstat_partition_total(nullptr, &partition, sizeof(partition), 1) == 1 && partition.online_cpus > 0) {
        cpu->coresPhysical = (uint16_t) partition.online_cpus;
    } else if (_system_configuration.smt_threads > 0) {
        cpu->coresPhysical = (uint16_t) (cpuTotal.ncpus / _system_configuration.smt_threads);
    } else {
        cpu->coresPhysical = cpu->coresOnline;
    }

    return nullptr;
}
