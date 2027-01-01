#include "detection/loadavg/loadavg.h"
#include "common/debug.h"

#include <errno.h>
#include <libperfstat.h>

const char* ffDetectLoadavg(double result[3]) {
    perfstat_cpu_total_t cpuTotal;
    if (perfstat_cpu_total(nullptr, &cpuTotal, sizeof(cpuTotal), 1) != 1) {
        FF_DEBUG("perfstat_cpu_total() failed: %s", strerror(errno));
        return "perfstat_cpu_total() failed";
    }

    for (int i = 0; i < 3; ++i) {
        result[i] = (double) cpuTotal.loadavg[i] / (double) (1 << SBITS);
    }

    return nullptr;
}
