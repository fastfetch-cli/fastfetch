#include "disk.h"
#include "common/debug.h"
#include "common/mallocHelper.h"
#include "common/strutil.h"

#include <errno.h>
#include <sys/mntctl.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/vmount.h>

static bool isPhysicalDevice(const struct vmount* mount) {
    const char* mountFrom = vmt2dataptr(mount, VMT_OBJECT);

    // Always show the root path
    if (ffStrEquals(vmt2dataptr(mount, VMT_STUB), "/")) {
        return true;
    }

    // Pseudo filesystems don't have a device in /dev
    if (!ffStrStartsWith(mountFrom, "/dev/")) {
        return false;
    }

    struct stat deviceStat;
    if (stat(mountFrom, &deviceStat) != 0) {
        return false;
    }

    // Ignore all devices that are not block devices
    if (!S_ISBLK(deviceStat.st_mode)) {
        return false;
    }

    return true;
}

static void detectType(const struct vmount* mount, FFDisk* disk) {
    if (mount->vmt_flags & MNT_REMOVABLE) {
        disk->type = FF_DISK_VOLUME_TYPE_EXTERNAL_BIT;
    } else {
        disk->type = FF_DISK_VOLUME_TYPE_REGULAR_BIT;
    }
    if (mount->vmt_flags & MNT_READONLY) {
        disk->type |= FF_DISK_VOLUME_TYPE_READONLY_BIT;
    }
}

static void detectStats(FFDiskOptions* options, const struct statvfs* fs, FFDisk* disk) {
    // Pseudo file systems such as procfs and ahafs report -1
    if (fs->f_blocks == (fsblkcnt_t) -1) {
        disk->bytesTotal = disk->bytesFree = 0;
    } else {
        disk->bytesTotal = (uint64_t) fs->f_blocks * fs->f_frsize;
        disk->bytesFree = (uint64_t) (options->calcType == FF_DISK_CALC_TYPE_FREE ? fs->f_bfree : fs->f_bavail) * fs->f_frsize;
    }

    if (fs->f_files == (fsfilcnt_t) -1) {
        disk->filesTotal = disk->filesUsed = 0;
    } else {
        disk->filesTotal = (uint64_t) fs->f_files;
        disk->filesUsed = disk->filesTotal - (uint64_t) fs->f_ffree;
    }

    ffStrbufSetNS(&disk->name, (uint32_t) strnlen(fs->f_fstr, sizeof(fs->f_fstr)), fs->f_fstr);
    ffStrbufTrimRightSpace(&disk->name);

    disk->createTime = 0;
}

const char* ffDetectDisksImpl(FFDiskOptions* options, FFlist* disks) {
    uint32_t bufSize = 0;
    if (mntctl(MCTL_QUERY, sizeof(bufSize), (char*) &bufSize) < 0) {
        FF_DEBUG("mntctl(MCTL_QUERY, sizeof(bufSize)) failed: %s", strerror(errno));
        return "mntctl(MCTL_QUERY, sizeof(bufSize)) failed";
    }

    // The mount table may grow between the calls. The needed size is then stored in the first word
    FF_AUTO_FREE char* buf = nullptr;
    int count = 0;
    for (int retry = 0; count == 0 && retry < 4; ++retry) {
        buf = (char*) realloc(buf, bufSize);
        count = mntctl(MCTL_QUERY, bufSize, buf);
        if (count == 0) {
            bufSize = *(uint32_t*) buf;
        }
    }
    if (count <= 0) {
        FF_DEBUG("mntctl(MCTL_QUERY, bufSize) failed: %s", strerror(errno));
        return "mntctl(MCTL_QUERY, bufSize) failed";
    }

    const struct vmount* mount = (const struct vmount*) buf;
    for (int i = 0; i < count; ++i, mount = (const struct vmount*) ((const char*) mount + mount->vmt_length)) {
        const char* mountpoint = vmt2dataptr(mount, VMT_STUB);

        if (__builtin_expect(options->folders.length, 0)) {
            if (!ffStrbufSeparatedContainS(&options->folders, mountpoint, FF_DISK_FOLDER_SEPARATOR)) {
                continue;
            }
        } else if (!isPhysicalDevice(mount)) {
            continue;
        }

        if (options->hideFolders.length && ffDiskMatchesFolderPatterns(&options->hideFolders, mountpoint, FF_DISK_FOLDER_SEPARATOR)) {
            continue;
        }

        struct statvfs fs;
        if (statvfs(mountpoint, &fs) != 0) {
            memset(&fs, 0, sizeof(fs));
        }

        // Like f_fstr, f_basetype is not necessarily NUL terminated
        uint32_t fsTypeLen = (uint32_t) strnlen(fs.f_basetype, sizeof(fs.f_basetype));
        if (options->hideFS.length && ffStrbufSeparatedContainNS(&options->hideFS, fsTypeLen, fs.f_basetype, ':')) {
            continue;
        }

        FFDisk* disk = FF_LIST_ADD(FFDisk, *disks);
        ffStrbufInitS(&disk->mountFrom, vmt2dataptr(mount, VMT_OBJECT));
        ffStrbufInitS(&disk->mountpoint, mountpoint);
        ffStrbufInitNS(&disk->filesystem, fsTypeLen, fs.f_basetype);
        ffStrbufInit(&disk->name);
        detectType(mount, disk);
        detectStats(options, &fs, disk);
    }

    return nullptr;
}
