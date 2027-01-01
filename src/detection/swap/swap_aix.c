#include "swap.h"
#include "common/debug.h"
#include "common/mallocHelper.h"

#include <errno.h>
#include <libperfstat.h>

const char* ffDetectSwap(FFlist* result) {
    int count = perfstat_pagingspace(nullptr, nullptr, sizeof(perfstat_pagingspace_t), 0);
    if (count < 0) {
        FF_DEBUG("perfstat_pagingspace() failed: %s", strerror(errno));
        return "perfstat_pagingspace() failed";
    }
    if (count == 0) {
        return nullptr;
    }

    FF_AUTO_FREE perfstat_pagingspace_t* spaces = (perfstat_pagingspace_t*) calloc((size_t) count, sizeof(*spaces));
    perfstat_id_t first = { .name = FIRST_PAGINGSPACE };
    count = perfstat_pagingspace(&first, spaces, sizeof(*spaces), count);
    if (count < 0) {
        FF_DEBUG("perfstat_pagingspace() failed: %s", strerror(errno));
        return "perfstat_pagingspace() failed";
    }

    for (int i = 0; i < count; ++i) {
        if (!spaces[i].active) {
            continue;
        }

        FFSwapResult* swap = FF_LIST_ADD(FFSwapResult, *result);
        spaces[i].name[sizeof(spaces[i].name) - 1] = '\0';
        ffStrbufInitS(&swap->name, spaces[i].name);
        swap->bytesTotal = (uint64_t) spaces[i].mb_size * 1024 * 1024;
        swap->bytesUsed = (uint64_t) spaces[i].mb_used * 1024 * 1024;
    }

    return nullptr;
}
