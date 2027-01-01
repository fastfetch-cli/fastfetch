#include "memory.h"
#include "common/debug.h"

#include <errno.h>
#include <libperfstat.h>

const char* ffDetectMemory(FFMemoryResult* ram) {
    perfstat_memory_total_t memory;
    if (perfstat_memory_total(nullptr, &memory, sizeof(memory), 1) != 1) {
        FF_DEBUG("perfstat_memory_total() failed: %s", strerror(errno));
        return "perfstat_memory_total() failed";
    }

    // perfstat reports 4K pages regardless of the page sizes in use
    // real_avail counts the file cache that can be reclaimed, like `svmon -G`
    ram->bytesTotal = (uint64_t) memory.real_total * 4096;
    ram->bytesUsed = (uint64_t) (memory.real_total - memory.real_avail) * 4096;

    return nullptr;
}
