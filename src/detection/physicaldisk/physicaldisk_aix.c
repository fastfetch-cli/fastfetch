#include "physicaldisk.h"
#include "common/debug.h"
#include "common/mallocHelper.h"

#include "common/io.h"
#include "common/strutil.h"

#include <errno.h>
#include <fcntl.h>
#include <libperfstat.h>
#include <sys/devinfo.h>
#include <sys/ioctl.h>
#include <sys/scsi.h>

// The exact capacity needs read access to the raw device. perfstat only knows the space usable by
// the volume group, and 0 for disks that are in none
static bool getDevInfo(const char* name, struct devinfo* info) {
    char path[sizeof("/dev/r") + IDENTIFIER_LENGTH];
    snprintf(path, sizeof(path), "/dev/r%s", name);
    // Don't take a SCSI reservation on the disk
    FF_AUTO_CLOSE_FD int fd = openx(path, O_RDONLY | O_CLOEXEC, 0, SC_NO_RESERVE);
    if (fd < 0) {
        FF_DEBUG("openx(%s) failed: %s", path, strerror(errno));
        return false;
    }

    if (ioctl(fd, IOCINFO, info) < 0) {
        FF_DEBUG("ioctl(%s, IOCINFO) failed: %s", path, strerror(errno));
        return false;
    }
    return info->devtype == DD_SCDISK || info->devtype == DD_DISK;
}

static uint64_t getCapacity(const struct devinfo* info) {
    if (info->flags & DF_LGDSK) {
        uint64_t blocks = ((uint64_t) (uint32_t) info->un.scdk64.hi_numblks << 32) | (uint32_t) info->un.scdk64.lo_numblks;
        return blocks * (uint64_t) (uint16_t) info->un.scdk64.blksize;
    }
    return (uint64_t) (uint32_t) info->un.scdk.numblks * (uint64_t) (uint16_t) info->un.scdk.blksize;
}

const char* ffDetectPhysicalDisk(FFlist* result, FFPhysicalDiskOptions* options) {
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
        disks[i].description[sizeof(disks[i].description) - 1] = '\0';
        const perfstat_disk_t* disk = &disks[i];

        // MPIO IBM 2076 FC Disk
        FF_STRBUF_AUTO_DESTROY name = ffStrbufCreateS(disk->description);
        if (name.length == 0) {
            ffStrbufSetS(&name, disk->name);
        }
        if (options->namePrefix.length && !ffStrbufStartsWithIgnCase(&name, &options->namePrefix)) {
            continue;
        }

        FFPhysicalDiskType type = FF_PHYSICALDISK_TYPE_NONE;
        uint64_t size = disk->size * 1024 * 1024;
        bool sizeKnown = true;

        if (ffStrStartsWith(disk->name, "cd")) {
            // Optical drives are not opened, as that would probe for a medium; without a size they count as unused
            type |= FF_PHYSICALDISK_TYPE_REMOVABLE;
        } else {
            struct devinfo info = {};
            if (getDevInfo(disk->name, &info)) {
                type |= FF_PHYSICALDISK_TYPE_FIXED;
                if ((info.flags & (DF_LGDSK | DF_IVAL)) == (DF_LGDSK | DF_IVAL) && (info.un.scdk64.flags & DF_SSD)) {
                    type |= FF_PHYSICALDISK_TYPE_SSD;
                }
                uint64_t capacity = getCapacity(&info);
                if (capacity > 0) {
                    size = capacity;
                }
            } else {
                sizeKnown = size > 0;
            }
        }

        if (size == 0 && sizeKnown) {
            if (options->hideType & FF_PHYSICALDISK_TYPE_UNUSED) {
                continue;
            }
            type |= FF_PHYSICALDISK_TYPE_UNUSED;
        }

        FFPhysicalDiskResult* device = FF_LIST_ADD(FFPhysicalDiskResult, *result);
        ffStrbufInitMove(&device->name, &name);
        ffStrbufInitF(&device->devPath, "/dev/%s", disk->name);
        ffStrbufInit(&device->serial);
        ffStrbufInit(&device->revision);
        ffStrbufInit(&device->interconnect);
        device->type = type;
        device->size = size;
        device->temperature = FF_PHYSICALDISK_TEMP_UNSET;
        device->percentUsed = FF_PHYSICALDISK_PERCENT_UNSET;
        device->availableSpare = FF_PHYSICALDISK_PERCENT_UNSET;
        device->criticalWarning = FF_PHYSICALDISK_WARNING_UNSET;
    }

    return nullptr;
}
