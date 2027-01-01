#include "uptime.h"
#include "common/debug.h"
#include "common/time.h"

#include <errno.h>
#include <libperfstat.h>
#include <unistd.h>
#include <utmp.h>

const char* ffDetectUptime(FFUptimeResult* result) {
    uint64_t now = ffTimeGetNow();

    // The tick counter is not affected by changes of the system time
    perfstat_cpu_total_t cpuTotal;
    if (perfstat_cpu_total(nullptr, &cpuTotal, sizeof(cpuTotal), 1) == 1) {
        result->uptime = (uint64_t) cpuTotal.lbolt * 1000 / (uint64_t) sysconf(_SC_CLK_TCK);
        result->bootTime = now - result->uptime;
        return nullptr;
    }
    FF_DEBUG("perfstat_cpu_total() failed: %s", strerror(errno));

    // getutxent() fails with EFAULT in 64-bit processes (AIX 7.3), so use the utmp API
    struct utmp* entry;
    setutent();
    while ((entry = getutent()) != nullptr) {
        if (entry->ut_type == BOOT_TIME) {
            result->bootTime = (uint64_t) entry->ut_time * 1000;
            break;
        }
    }
    endutent();

    if (result->bootTime == 0 || result->bootTime > now) {
        return "No boot time found in utmp";
    }

    result->uptime = now - result->bootTime;
    return nullptr;
}
