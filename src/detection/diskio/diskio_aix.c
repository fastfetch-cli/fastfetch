#include "diskio.h"
#include "common/debug.h"
#include "common/mallocHelper.h"

#include <errno.h>
#include <libperfstat.h>

const char* ffDiskIOGetIoCounters(FFlist* result, FFDiskIOOptions* options) {
    int count = perfstat_disk(nullptr, nullptr, sizeof(perfstat_disk_t), 0);
    if (count < 0) {
        FF_DEBUG("perfstat_disk() failed: %s", strerror(errno));
        return "perfstat_disk() failed";
    }
    if (count == 0) {
        return nullptr;
    }

    FF_AUTO_FREE perfstat_disk_t* disks = (perfstat_disk_t*) calloc((size_t) count, sizeof(*disks));
    perfstat_id_t first = { .name = FIRST_DISK };
    count = perfstat_disk(&first, disks, sizeof(*disks), count);
    if (count < 0) {
        FF_DEBUG("perfstat_disk() failed: %s", strerror(errno));
        return "perfstat_disk() failed";
    }

    for (int i = 0; i < count; ++i) {
        disks[i].name[sizeof(disks[i].name) - 1] = '\0';
        const perfstat_disk_t* disk = &disks[i];

        if (options->namePrefix.length && strncmp(disk->name, options->namePrefix.chars, options->namePrefix.length) != 0) {
            continue;
        }

        FFDiskIOResult* device = FF_LIST_ADD(FFDiskIOResult, *result);
        ffStrbufInitS(&device->name, disk->name);
        ffStrbufInitF(&device->devPath, "/dev/%s", disk->name);
        device->bytesRead = disk->rblks * disk->bsize;
        device->bytesWritten = disk->wblks * disk->bsize;
        device->readCount = disk->__rxfers;
        device->writeCount = disk->xfers - disk->__rxfers;
    }

    return nullptr;
}
