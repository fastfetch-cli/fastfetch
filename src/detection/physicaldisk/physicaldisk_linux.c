#include "physicaldisk.h"
#include "common/debug.h"
#include "common/io.h"
#include "common/properties.h"
#include "common/strutil.h"

#include <ctype.h>
#include <limits.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/sysmacros.h>

#ifdef FF_HAVE_DBUS
    #include "common/dbus.h"

    #define FF_UDISKS_BUS "org.freedesktop.UDisks2"
    #define FF_UDISKS_NVME_CONTROLLER "org.freedesktop.UDisks2.NVMe.Controller"
    #define FF_UDISKS_DRIVE_ATA "org.freedesktop.UDisks2.Drive.Ata"

static bool hasUDisks(FFDBusData* dbus) {
    DBusMessage* reply = ffDBusGetMethodReply(dbus, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", FF_UDISKS_BUS, nullptr);
    if (reply == nullptr) {
        return false;
    }

    bool result = false;
    DBusMessageIter iter;
    if (dbus->lib->ffdbus_message_iter_init(reply, &iter)) {
        ffDBusGetBool(dbus, &iter, &result);
    }
    dbus->lib->ffdbus_message_unref(reply);
    return result;
}

static FFPhysicalDiskWarning parseCriticalWarning(FFDBusData* dbus, DBusMessage* reply) {
    DBusMessageIter iter;
    if (!dbus->lib->ffdbus_message_iter_init(reply, &iter) || dbus->lib->ffdbus_message_iter_get_arg_type(&iter) != DBUS_TYPE_VARIANT) {
        return FF_PHYSICALDISK_WARNING_UNSET;
    }

    DBusMessageIter arrayIter;
    dbus->lib->ffdbus_message_iter_recurse(&iter, &arrayIter);
    if (dbus->lib->ffdbus_message_iter_get_arg_type(&arrayIter) != DBUS_TYPE_ARRAY) {
        return FF_PHYSICALDISK_WARNING_UNSET;
    }

    FFPhysicalDiskWarning result = FF_PHYSICALDISK_WARNING_NONE;
    DBusMessageIter stringIter;
    dbus->lib->ffdbus_message_iter_recurse(&arrayIter, &stringIter);
    while (dbus->lib->ffdbus_message_iter_get_arg_type(&stringIter) == DBUS_TYPE_STRING) {
        const char* value;
        dbus->lib->ffdbus_message_iter_get_basic(&stringIter, &value);

        if (ffStrEquals(value, "spare")) {
            result |= FF_PHYSICALDISK_WARNING_SPARE;
        } else if (ffStrEquals(value, "temperature")) {
            result |= FF_PHYSICALDISK_WARNING_TEMPERATURE;
        } else if (ffStrEquals(value, "degraded")) {
            result |= FF_PHYSICALDISK_WARNING_RELIABILITY;
        } else if (ffStrEquals(value, "readonly")) {
            result |= FF_PHYSICALDISK_WARNING_READONLY;
        } else if (ffStrEquals(value, "volatile_mem")) {
            result |= FF_PHYSICALDISK_WARNING_BACKUP;
        } else if (ffStrEquals(value, "pmr_readonly")) {
            result |= FF_PHYSICALDISK_WARNING_PMR_READONLY;
        }

        dbus->lib->ffdbus_message_iter_next(&stringIter);
    }
    return result;
}

static void parseSmartAttributes(FFDBusData* dbus, DBusMessage* reply, FFPhysicalDiskResult* device) {
    DBusMessageIter iter;
    if (!dbus->lib->ffdbus_message_iter_init(reply, &iter) || dbus->lib->ffdbus_message_iter_get_arg_type(&iter) != DBUS_TYPE_ARRAY) {
        return;
    }

    DBusMessageIter dictIter;
    dbus->lib->ffdbus_message_iter_recurse(&iter, &dictIter);
    while (dbus->lib->ffdbus_message_iter_get_arg_type(&dictIter) == DBUS_TYPE_DICT_ENTRY) {
        DBusMessageIter entryIter;
        dbus->lib->ffdbus_message_iter_recurse(&dictIter, &entryIter);
        if (dbus->lib->ffdbus_message_iter_get_arg_type(&entryIter) != DBUS_TYPE_STRING) {
            break;
        }

        const char* key;
        dbus->lib->ffdbus_message_iter_get_basic(&entryIter, &key);
        dbus->lib->ffdbus_message_iter_next(&entryIter);

        uint64_t value;
        if (ffStrEquals(key, "percent_used")) {
            if (ffDBusGetUint(dbus, &entryIter, &value)) {
                device->percentUsed = (uint8_t) (value > 254 ? 254 : value);
            }
        } else if (ffStrEquals(key, "avail_spare")) {
            if (ffDBusGetUint(dbus, &entryIter, &value)) {
                device->availableSpare = (uint8_t) (value > 100 ? 100 : value);
            }
        }

        dbus->lib->ffdbus_message_iter_next(&dictIter);
    }
}

static void detectNvmeHealth(FFDBusData* dbus, const char* drivePath, FFPhysicalDiskResult* device) {
    uint64_t smartUpdated = 0;
    if (!ffDBusGetPropertyUint(dbus, FF_UDISKS_BUS, drivePath, FF_UDISKS_NVME_CONTROLLER, "SmartUpdated", &smartUpdated)) {
        FF_DEBUG("%s has no NVMe controller interface", drivePath);
        return;
    }
    if (smartUpdated == 0) {
        FF_DEBUG("udisks has not collected SMART data of %s yet", drivePath);
        return;
    }

    DBusMessage* reply = ffDBusGetProperty(dbus, FF_UDISKS_BUS, drivePath, FF_UDISKS_NVME_CONTROLLER, "SmartCriticalWarning");
    if (reply == nullptr) {
        FF_DEBUG("Failed to get SmartCriticalWarning of %s", drivePath);
        return;
    }
    device->criticalWarning = parseCriticalWarning(dbus, reply);
    dbus->lib->ffdbus_message_unref(reply);

    reply = ffDBusGetMethodReplyEmptyDict(dbus, FF_UDISKS_BUS, drivePath, FF_UDISKS_NVME_CONTROLLER, "SmartGetAttributes");
    if (reply == nullptr) {
        FF_DEBUG("SmartGetAttributes failed for %s", drivePath);
        return;
    }
    parseSmartAttributes(dbus, reply, device);
    dbus->lib->ffdbus_message_unref(reply);
}

static void detectAtaHealth(FFDBusData* dbus, const char* drivePath, FFPhysicalDiskResult* device) {
    DBusMessage* reply = ffDBusGetAllProperties(dbus, FF_UDISKS_BUS, drivePath, FF_UDISKS_DRIVE_ATA);
    if (reply == nullptr) {
        FF_DEBUG("%s has no ATA interface", drivePath);
        return;
    }

    bool smartFailing = false;
    uint64_t smartUpdated = 0;
    DBusMessageIter iter;
    if (dbus->lib->ffdbus_message_iter_init(reply, &iter) && dbus->lib->ffdbus_message_iter_get_arg_type(&iter) == DBUS_TYPE_ARRAY) {
        DBusMessageIter dictIter;
        dbus->lib->ffdbus_message_iter_recurse(&iter, &dictIter);
        while (dbus->lib->ffdbus_message_iter_get_arg_type(&dictIter) == DBUS_TYPE_DICT_ENTRY) {
            DBusMessageIter entryIter;
            dbus->lib->ffdbus_message_iter_recurse(&dictIter, &entryIter);
            if (dbus->lib->ffdbus_message_iter_get_arg_type(&entryIter) != DBUS_TYPE_STRING) {
                break;
            }

            const char* key;
            dbus->lib->ffdbus_message_iter_get_basic(&entryIter, &key);
            dbus->lib->ffdbus_message_iter_next(&entryIter);

            if (ffStrEquals(key, "SmartUpdated")) {
                ffDBusGetUint(dbus, &entryIter, &smartUpdated);
            } else if (ffStrEquals(key, "SmartFailing")) {
                ffDBusGetBool(dbus, &entryIter, &smartFailing);
            }

            dbus->lib->ffdbus_message_iter_next(&dictIter);
        }
    }
    dbus->lib->ffdbus_message_unref(reply);

    if (smartUpdated == 0) {
        FF_DEBUG("udisks has not collected SMART data of %s yet", drivePath);
        return;
    }
    if (device->criticalWarning == FF_PHYSICALDISK_WARNING_UNSET) {
        device->criticalWarning = FF_PHYSICALDISK_WARNING_NONE;
    }
    if (smartFailing) {
        device->criticalWarning |= FF_PHYSICALDISK_WARNING_FAILING;
    }
}

static void detectHealth(FFlist* result) {
    FF_DBUS_AUTO_DESTROY_DATA FFDBusData dbus = {};
    const char* error = ffDBusLoadData(DBUS_BUS_SYSTEM, &dbus);
    if (error) {
        FF_DEBUG("%s", error);
        return;
    }
    if (!hasUDisks(&dbus)) {
        FF_DEBUG("udisks2 is not running");
        return;
    }

    FF_LIST_FOR_EACH (FFPhysicalDiskResult, device, *result) {
        if (device->type & FF_PHYSICALDISK_TYPE_VIRTUAL) {
            continue;
        }

        char blockPath[128];
        snprintf(blockPath, ARRAY_SIZE(blockPath), "/org/freedesktop/UDisks2/block_devices/%s", device->devPath.chars + strlen("/dev/"));

        FF_STRBUF_AUTO_DESTROY drivePath = ffStrbufCreate();
        if (!ffDBusGetPropertyString(&dbus, FF_UDISKS_BUS, blockPath, "org.freedesktop.UDisks2.Block", "Drive", &drivePath) || drivePath.length <= 1) {
            FF_DEBUG("Failed to get udisks drive of %s", device->devPath.chars);
            continue;
        }

        if (ffStrbufStartsWithS(&device->devPath, "/dev/nvme")) {
            detectNvmeHealth(&dbus, drivePath.chars, device);
        } else {
            detectAtaHealth(&dbus, drivePath.chars, device);
        }
    }
}
#endif

// Scans `<dfd>/hwmon<digits>/temp1_input`. The directory fd may be O_PATH;
// `openat(dfd, ".", ...)` gives us an fd that fdopendir() can consume.
static double detectTempFromHwmonDir(int dfd) {
    int dirFd = openat(dfd, ".", O_RDONLY | O_CLOEXEC | O_DIRECTORY);
    if (dirFd < 0) {
        return FF_PHYSICALDISK_TEMP_UNSET;
    }

    FF_AUTO_CLOSE_DIR DIR* dirp = fdopendir(dirFd);
    if (dirp == nullptr) {
        close(dirFd);
        return FF_PHYSICALDISK_TEMP_UNSET;
    }

    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (entry->d_type != DT_DIR && entry->d_type != DT_UNKNOWN) {
            continue;
        }

        const char* name = entry->d_name;
        if (!ffStrStartsWith(name, "hwmon")) {
            continue;
        }
        const char* digits = name + strlen("hwmon");
        if (!ffCharIsDigit(*digits)) {
            continue;
        }
        while (ffCharIsDigit(*digits)) {
            digits++;
        }
        if (*digits != '\0') { // Reject names like `hwmon12foo`
            continue;
        }

        char pathHwmon[sizeof(entry->d_name) + sizeof("/temp1_input")];
        snprintf(pathHwmon, ARRAY_SIZE(pathHwmon), "%s/temp1_input", name);
        char buffer[64];
        ssize_t size = ffReadFileDataRelative(dfd, pathHwmon, ARRAY_SIZE(buffer) - 1, buffer);
        if (size > 0) {
            buffer[size] = '\0';
            double temp = strtod(buffer, nullptr);
            return temp > 0 && temp < 10000000 /*VMware*/ ? temp / 1000 : FF_PHYSICALDISK_TEMP_UNSET;
        }
    }

    return FF_PHYSICALDISK_TEMP_UNSET;
}

static double detectDiskTemp(int devfd) {
    // NVMe controllers expose hwmonN directly under /sys/block/<dev>/device
    double temp = detectTempFromHwmonDir(devfd);
    if (temp != FF_PHYSICALDISK_TEMP_UNSET) {
        return temp;
    }

    // drivetemp (SATA/SAS) registers hwmonN under /sys/block/<dev>/device/hwmon
    FF_AUTO_CLOSE_FD int hwmonFd = openat(devfd, "hwmon", O_RDONLY | O_CLOEXEC | O_PATH | O_DIRECTORY);
    if (hwmonFd < 0) {
        return FF_PHYSICALDISK_TEMP_UNSET;
    }
    return detectTempFromHwmonDir(hwmonFd);
}

// `/sys/block/dm-N/dm/name` holds the name given to the device mapper, e.g. `pve-data`
// for an LVM logical volume or `cryptroot` for a LUKS container. It tells far more than
// `dm-0`, which is all the block device name itself carries.
static void detectDeviceMapperName(int dfd, const char* devName, FFstrbuf* name) {
    ffStrbufSetS(name, devName);

    if (!ffStrStartsWith(devName, "dm-") || !ffCharIsDigit(devName[3])) {
        return;
    }

    if (!ffReadFileBufferRelative(dfd, "dm/name", name)) {
        ffStrbufSetS(name, devName);
        return;
    }

    ffStrbufTrimRightSpace(name);

    if (name->length == 0) {
        ffStrbufSetS(name, devName);
        return;
    }

    // LVM escapes a literal `-` of a volume group or logical volume name as `--`,
    // so `pve--vg-ubuntu--lv` is the logical volume `ubuntu-lv` in the volume group `pve-vg`.
    uint32_t writeIndex = 0;
    for (uint32_t readIndex = 0; readIndex < name->length; ++readIndex) {
        char c = name->chars[readIndex];
        name->chars[writeIndex++] = c;
        if (c == '-' && readIndex + 1 < name->length && name->chars[readIndex + 1] == '-') {
            ++readIndex;
        }
    }
    name->chars[writeIndex] = '\0';
    name->length = writeIndex;
}

// Device nodes in these directories are symlinks named by whoever created the device —
// udev, mdadm, ZFS — so they carry a name the kernel name does not. `/dev/zvol` nests.
static const char* const FF_PHYSICALDISK_NAME_ROOTS[] = {
    "/dev/mapper",
    "/dev/md",
    "/dev/zvol",
};

#define FF_PHYSICALDISK_MAX_NAME_DEPTH 8

static bool isVirtualDiskUnnamed(const FFPhysicalDiskResult* device) {
    return (device->type & FF_PHYSICALDISK_TYPE_VIRTUAL) != 0 &&
        ffStrbufEqualS(&device->name, device->devPath.chars + strlen("/dev/"));
}

// `/sys/block/<dev>/dev` holds `major:minor`.
static bool detectDeviceRdev(const char* devName, dev_t* rdev) {
    char path[64];
    snprintf(path, ARRAY_SIZE(path), "/sys/block/%s/dev", devName);

    char buffer[32];
    ssize_t size = ffReadFileData(path, ARRAY_SIZE(buffer) - 1, buffer);
    if (size <= 0) {
        return false;
    }
    buffer[size] = '\0';

    unsigned majorNumber = 0;
    unsigned minorNumber = 0;
    if (sscanf(buffer, "%u:%u", &majorNumber, &minorNumber) != 2) {
        return false;
    }

    *rdev = makedev(majorNumber, minorNumber);
    return true;
}

// Names the still unnamed virtual disks after the symlink that points at them. The path
// relative to the root is the name, so `/dev/zvol/rpool/vm-100-disk-0` becomes
// `rpool/vm-100-disk-0` while the flat roots keep their plain file name.
static void matchVirtualDiskNames(FFstrbuf* path, uint32_t rootLength, dev_t* rdevs, FFlist* result, int depth) {
    if (depth > FF_PHYSICALDISK_MAX_NAME_DEPTH) {
        return;
    }

    FF_AUTO_CLOSE_DIR DIR* dir = opendir(path->chars);
    if (dir == nullptr) {
        return;
    }

    uint32_t pathLength = path->length;

    struct dirent* entry;
    while ((entry = readdir(dir)) != nullptr) {
        if (entry->d_name[0] == '.') {
            continue;
        }

        ffStrbufAppendC(path, '/');
        ffStrbufAppendS(path, entry->d_name);

        struct stat entryStat;
        if (entry->d_type == DT_DIR) {
            matchVirtualDiskNames(path, rootLength, rdevs, result, depth + 1);
        } else if (stat(path->chars, &entryStat) == 0) {
            if (S_ISDIR(entryStat.st_mode)) { // DT_UNKNOWN on filesystems without d_type
                matchVirtualDiskNames(path, rootLength, rdevs, result, depth + 1);
            } else if (S_ISBLK(entryStat.st_mode)) {
                for (uint32_t i = 0; i < result->length; ++i) {
                    if (rdevs[i] == 0 || rdevs[i] != entryStat.st_rdev) {
                        continue;
                    }

                    FFPhysicalDiskResult* device = FF_LIST_GET(FFPhysicalDiskResult, *result, i);
                    if (isVirtualDiskUnnamed(device)) {
                        ffStrbufSetS(&device->name, path->chars + rootLength + 1);
                    }
                    rdevs[i] = 0; // A device is named at most once
                    break;
                }
            }
        }

        ffStrbufSubstrBefore(path, pathLength);
    }
}

static void detectVirtualDiskNames(FFlist* result) {
    if (result->length == 0) {
        return;
    }

    dev_t* rdevs = calloc(result->length, sizeof(dev_t));
    if (rdevs == nullptr) {
        return;
    }

    bool anyUnnamed = false;
    for (uint32_t i = 0; i < result->length; ++i) {
        const FFPhysicalDiskResult* device = FF_LIST_GET(FFPhysicalDiskResult, *result, i);
        if (isVirtualDiskUnnamed(device)) {
            anyUnnamed |= detectDeviceRdev(device->devPath.chars + strlen("/dev/"), &rdevs[i]);
        }
    }

    if (anyUnnamed) {
        FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
        for (uint32_t i = 0; i < ARRAY_SIZE(FF_PHYSICALDISK_NAME_ROOTS); ++i) {
            ffStrbufSetS(&path, FF_PHYSICALDISK_NAME_ROOTS[i]);
            matchVirtualDiskNames(&path, path.length, rdevs, result, 0);
        }
    }

    free(rdevs);
}

static void parsePhysicalDisk(int dfd, const char* devName, FFPhysicalDiskOptions* options, FFlist* result) {
    uint64_t size = 0;

    {
        char blkSize[32];
        ssize_t fileSize = ffReadFileDataRelative(dfd, "size", ARRAY_SIZE(blkSize) - 1, blkSize);
        if (fileSize > 0) {
            blkSize[fileSize] = 0;
            size = (uint64_t) strtoull(blkSize, nullptr, 10) * 512;
        }
    }

    FFPhysicalDiskType type = FF_PHYSICALDISK_TYPE_NONE;
    if (size == 0) {
        if (options->hideType & FF_PHYSICALDISK_TYPE_UNUSED) {
            return;
        }

        type |= FF_PHYSICALDISK_TYPE_UNUSED;
    }

    int devfd = openat(dfd, "device", O_RDONLY | O_CLOEXEC | O_PATH | O_DIRECTORY);

    if (devfd < 0) {
        if (options->hideType & FF_PHYSICALDISK_TYPE_VIRTUAL) {
            return;
        }

        type |= FF_PHYSICALDISK_TYPE_VIRTUAL;
    }

    FF_STRBUF_AUTO_DESTROY name = ffStrbufCreate();

    if (devfd > 0) {
        if (ffAppendFileBufferRelative(devfd, "vendor", &name)) {
            ffStrbufTrimRightSpace(&name);
            if (name.length > 0) {
                ffStrbufAppendC(&name, ' ');
            }
        }

        ffAppendFileBufferRelative(devfd, "model", &name);
        ffStrbufTrimRightSpace(&name);

        if (name.length == 0) {
            detectDeviceMapperName(dfd, devName, &name);
        }

        if (ffStrStartsWith(devName, "nvme")) {
            int devid, nsid;
            if (sscanf(devName, "nvme%dn%d", &devid, &nsid) == 2) {
                bool multiNs = nsid > 1;
                if (!multiNs) {
                    char pathSysBlock[32];
                    snprintf(pathSysBlock, ARRAY_SIZE(pathSysBlock), "/dev/nvme%dn2", devid);
                    multiNs = access(pathSysBlock, F_OK) == 0;
                }
                if (multiNs) {
                    // In Asahi Linux, there are multiple namespaces for the same NVMe drive.
                    ffStrbufAppendF(&name, " - %d", nsid);
                }
            }
        }

        if (options->namePrefix.length && !ffStrbufStartsWith(&name, &options->namePrefix)) {
            return;
        }
    } else {
        detectDeviceMapperName(dfd, devName, &name);
    }

    FFPhysicalDiskResult* device = FF_LIST_ADD(FFPhysicalDiskResult, *result);
    ffStrbufInitMove(&device->name, &name);
    ffStrbufInitF(&device->devPath, "/dev/%s", devName);
    ffStrbufInit(&device->serial);
    ffStrbufInit(&device->revision);
    ffStrbufInit(&device->interconnect);
    device->type = type;
    device->size = size;
    device->temperature = FF_PHYSICALDISK_TEMP_UNSET;
    device->percentUsed = FF_PHYSICALDISK_PERCENT_UNSET;
    device->availableSpare = FF_PHYSICALDISK_PERCENT_UNSET;
    device->criticalWarning = FF_PHYSICALDISK_WARNING_UNSET;

    bool isVirtio = false;
    if (devfd > 0) {
        if (ffStrStartsWith(devName, "nvme")) {
            ffStrbufSetStatic(&device->interconnect, "NVMe");
        } else if (ffStrStartsWith(devName, "mmcblk")) {
            ffStrbufSetStatic(&device->interconnect, "MMC");
        } else {
            char pathSysDeviceLink[64];
            snprintf(pathSysDeviceLink, ARRAY_SIZE(pathSysDeviceLink), "/sys/block/%s/device", devName);
            char pathSysDeviceReal[PATH_MAX];
            if (realpath(pathSysDeviceLink, pathSysDeviceReal)) {
                if (strstr(pathSysDeviceReal, "/usb") != nullptr) {
                    ffStrbufSetStatic(&device->interconnect, "USB");
                } else if (strstr(pathSysDeviceReal, "/ata") != nullptr) {
                    ffStrbufSetStatic(&device->interconnect, "ATA");
                } else if (strstr(pathSysDeviceReal, "/scsi") != nullptr) {
                    ffStrbufSetStatic(&device->interconnect, "SCSI");
                } else if (strstr(pathSysDeviceReal, "/nvme") != nullptr) {
                    ffStrbufSetStatic(&device->interconnect, "NVMe");
                } else if (strstr(pathSysDeviceReal, "/virtio") != nullptr) {
                    ffStrbufSetStatic(&device->interconnect, "VirtIO");
                    isVirtio = true; // VirtIO devices are virtual, but we still want to report it
                } else {
                    if (ffAppendFileBufferRelative(devfd, "transport", &device->interconnect)) {
                        ffStrbufTrimRightSpace(&device->interconnect);
                    }
                }
            }
        }
    } else {
        ffStrbufSetStatic(&device->interconnect, "Virtual");
    }

    if (devfd > 0 && !isVirtio) {
        char isRotationalChar = '1';
        if (ffReadFileDataRelative(dfd, "queue/rotational", 1, &isRotationalChar) > 0) {
            device->type |= isRotationalChar == '1' ? FF_PHYSICALDISK_TYPE_HDD : FF_PHYSICALDISK_TYPE_SSD;
        }

        if (ffReadFileBufferRelative(devfd, "serial", &device->serial)) {
            ffStrbufTrimSpace(&device->serial);
        }

        if (ffReadFileBufferRelative(devfd, "firmware_rev", &device->revision) ||
            ffReadFileBufferRelative(devfd, "rev", &device->revision)) {
            ffStrbufTrimRightSpace(&device->revision);
        }

        if (options->temp) {
            device->temperature = detectDiskTemp(devfd);
        }
    }

    {
        char removableChar = '0';
        if (ffReadFileDataRelative(dfd, "removable", 1, &removableChar) > 0) {
            device->type |= removableChar == '1' ? FF_PHYSICALDISK_TYPE_REMOVABLE : FF_PHYSICALDISK_TYPE_FIXED;
        }
    }

    {
        char roChar = '0';
        if (ffReadFileDataRelative(dfd, "ro", 1, &roChar) > 0) {
            device->type |= roChar == '1' ? FF_PHYSICALDISK_TYPE_READONLY : FF_PHYSICALDISK_TYPE_READWRITE;
        }
    }
}

const char* ffDetectPhysicalDisk(FFlist* result, FFPhysicalDiskOptions* options) {
    FF_AUTO_CLOSE_DIR DIR* sysBlockDirp = opendir("/sys/block/");
    if (sysBlockDirp == nullptr) {
        FF_DEBUG("opendir(\"/sys/block/\") failed: %s", strerror(errno));
        return "opendir(\"/sys/block/\") == nullptr";
    }

    struct dirent* sysBlockEntry;
    while ((sysBlockEntry = readdir(sysBlockDirp)) != nullptr) {
        const char* const devName = sysBlockEntry->d_name;

        if (devName[0] == '.') {
            continue;
        }

        char pathSysBlock[sizeof("/sys/block/") + sizeof(sysBlockEntry->d_name)];
        snprintf(pathSysBlock, ARRAY_SIZE(pathSysBlock), "/sys/block/%s", devName);

        int dfd = openat(dirfd(sysBlockDirp), devName, O_RDONLY | O_CLOEXEC | O_PATH | O_DIRECTORY);
        if (dfd > 0) {
            parsePhysicalDisk(dfd, devName, options, result);
        }
    }

    detectVirtualDiskNames(result);

#ifdef FF_HAVE_DBUS
    if (options->health) {
        detectHealth(result);
    }
#endif

    return nullptr;
}
