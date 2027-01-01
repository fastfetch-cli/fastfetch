#include "processes.h"
#include "common/debug.h"

#include <errno.h>
#include <procinfo.h>
#include <sys/proc.h>

const char* ffDetectProcesses(const FFProcessesOptions* options, FFProcessesResult* result) {
    struct procentry64 procs[64];
    pid_t index = 0;

    while (true) {
        int count = getprocs64(procs, sizeof(procs[0]), nullptr, 0, &index, (int) ARRAY_SIZE(procs));
        if (count < 0) {
            FF_DEBUG("getprocs64() failed: %s", strerror(errno));
            return "getprocs64() failed";
        }

        for (int i = 0; i < count; ++i) {
            if (procs[i].pi_state == SNONE || procs[i].pi_state == SIDL) {
                continue;
            }
            if (!options->countKprocs && (procs[i].pi_flags & SKPROC)) {
                continue;
            }

            ++result->processes;
            result->threads += procs[i].pi_thcount;
        }

        if (count < (int) ARRAY_SIZE(procs)) {
            break;
        }
    }

    return nullptr;
}
