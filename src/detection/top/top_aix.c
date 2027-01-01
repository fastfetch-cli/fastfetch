#include "top.h"
#include "common/debug.h"

#include <errno.h>
#include <procinfo.h>
#include <sys/proc.h>

const char* ffTopGetProcessSnapshot(FFlist* snapshots, [[maybe_unused]] FFTopTypes showTypes) {
    struct procentry64 procs[64];
    pid_t index = 0;

    while (true) {
        int count = getprocs64(procs, sizeof(procs[0]), nullptr, 0, &index, (int) ARRAY_SIZE(procs));
        if (count < 0) {
            FF_DEBUG("getprocs64() failed: %s", strerror(errno));
            return "getprocs64() failed";
        }

        for (int i = 0; i < count; ++i) {
            const struct procentry64* proc = &procs[i];

            if (proc->pi_state != SACTIVE && proc->pi_state != SSTOP) {
                continue;
            }
            if (proc->pi_flags & SKPROC) {
                continue;
            }

            FFTopProcessSnapshot* item = FF_LIST_ADD(FFTopProcessSnapshot, *snapshots);

            ffStrbufInitS(&item->name, proc->pi_comm);

            item->pid = (uint32_t) proc->pi_pid;

            // getprocs64 stores nanoseconds in tv_usec
            item->cpuTime = (uint64_t) (proc->pi_ru.ru_utime.tv_sec + proc->pi_ru.ru_stime.tv_sec) * 1000 +
                (uint64_t) (proc->pi_ru.ru_utime.tv_usec + proc->pi_ru.ru_stime.tv_usec) / 1000000;

            // pi_drss and pi_trss are counted in 4K pages whatever page size the segments use,
            // so they must not be shifted by pi_data_l2psize and pi_text_l2psize
            item->memBytes = (proc->pi_drss + proc->pi_trss) * 4096;

            item->startTime = (uint64_t) proc->pi_start * 1000;

            // pi_ioch doesn't tell the characters read from the ones written
            item->bytesRead = 0;
            item->bytesWritten = 0;
            item->threads = proc->pi_thcount;
        }

        if (count < (int) ARRAY_SIZE(procs)) {
            break;
        }
    }

    return nullptr;
}
