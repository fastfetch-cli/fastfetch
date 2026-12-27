#include "fastfetch.h"
#include "detection/cpuusage/cpuusage.h"
#include "common/debug.h"
#include "common/io.h"

#include <stdio.h>
#include <inttypes.h>

const char* ffGetCpuUsageInfo(FFlist* cpuTimes) {
    FF_AUTO_CLOSE_FILE FILE* file = fopen("/proc/stat", "re");
    // Skip the aggregate line. Each CPU line has a label and ten uint64_t counters.
    char line[256];
    if (!file || !fgets(line, ARRAY_SIZE(line), file)) {
        FF_DEBUG("Reading \"/proc/stat\" failed: %s", strerror(errno));
#ifdef __ANDROID__
        return "Accessing \"/proc/stat\" is restricted on Android O+";
#else
        return "Reading \"/proc/stat\" failed";
#endif
    }

    while (fgets(line, ARRAY_SIZE(line), file)) {
        uint64_t user, nice, system, idle, iowait, irq, softirq;
        if (sscanf(line, "cpu%*d%" SCNu64 "%" SCNu64 "%" SCNu64 "%" SCNu64 "%" SCNu64 "%" SCNu64 "%" SCNu64, &user, &nice, &system, &idle, &iowait, &irq, &softirq) != 7) {
            break;
        }

        uint64_t inUse = user + nice + system + irq + softirq;
        FFCpuUsageInfo* info = FF_LIST_ADD(FFCpuUsageInfo, *cpuTimes);
        *info = (FFCpuUsageInfo){
            .inUseAll = inUse,
            .totalAll = inUse + idle + iowait,
        };
    }

    return ferror(file) ? "Reading \"/proc/stat\" failed" : nullptr;
}
