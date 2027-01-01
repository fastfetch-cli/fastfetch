#include "fastfetch.h"
#include "common/debug.h"
#include "detection/cpuusage/cpuusage.h"

#include <errno.h>
#include <libperfstat.h>

const char* ffGetCpuUsageInfo(FFlist* cpuTimes) {
    // Idle SMT threads and folded virtual processors don't accumulate any ticks in perfstat_cpu(),
    // so only the times of the whole partition can be sampled reliably
    perfstat_partition_total_t partition;
    if (perfstat_partition_total(nullptr, &partition, sizeof(partition), 1) != 1) {
        FF_DEBUG("perfstat_partition_total() failed: %s", strerror(errno));
        return "perfstat_partition_total() failed";
    }

    // Physical (PURR based) tics relative to the entitled capacity, like lparstat and nmon.
    // An uncapped partition can consume more than its entitlement; the usage is then relative to what it consumed
    static uint64_t lastInUse, lastPurr, lastTimebase, lastDonated, inUseTotal, total;
    uint64_t inUse = (uint64_t) (partition.puser + partition.psys);
    uint64_t purr = inUse + (uint64_t) (partition.pidle + partition.pwait);
    uint64_t timebase = (uint64_t) partition.timebase_last;
    // A dedicated partition that donates cycles doesn't account them in its own PURR
    uint64_t donated = 0;
    if (!partition.type.b.shared_enabled && partition.type.b.donate_enabled) {
        uint64_t busy = (uint64_t) (partition.busy_donated_purr + partition.busy_stolen_purr);
        inUse += busy;
        donated = busy + (uint64_t) (partition.idle_donated_purr + partition.idle_stolen_purr);
    }
    if (inUse < lastInUse || purr < lastPurr || timebase < lastTimebase || donated < lastDonated) {
        // The counters restarted, e.g. after a partition migration
        lastTimebase = 0;
    }
    if (lastTimebase != 0) {
        inUseTotal += inUse - lastInUse;
        uint64_t capacity = purr - lastPurr + (donated - lastDonated);
        if (partition.type.b.shared_enabled) {
            uint64_t entitled = (timebase - lastTimebase) * (uint32_t) partition.entitled_proc_capacity / 100;
            if (entitled > capacity) {
                capacity = entitled;
            }
        }
        total += capacity;
    }
    lastInUse = inUse;
    lastPurr = purr;
    lastTimebase = timebase;
    lastDonated = donated;

    FFCpuUsageInfo* info = FF_LIST_ADD(FFCpuUsageInfo, *cpuTimes);
    *info = (FFCpuUsageInfo) {
        .inUseAll = inUseTotal,
        .totalAll = total,
    };

    return nullptr;
}
