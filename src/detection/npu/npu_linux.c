#include "npu.h"
#include "common/debug.h"
#include "common/io.h"
#include "common/properties.h"
#include "common/strutil.h"
#include "detection/cpu/cpu.h"

#include <dirent.h>
#include <errno.h>
#include <strings.h>

// AMD XDNA exposes its AIE array geometry (cols x rows) through a DRM accel ioctl.
// The UAPI header ships with modern kernel headers; fall back gracefully when absent.
// `amdxdna_accel.h` includes `drm.h` itself, and minimal toolchains ship the accel
// header without it, so `drm.h` has to be probed separately.
#if __has_include(<drm/amdxdna_accel.h>) && (FF_HAVE_DRM || __has_include(<drm/drm.h>))
    #include <fcntl.h>
    #include <sys/ioctl.h>
    #include <drm/amdxdna_accel.h>
    #include <linux/version.h>
    #define FF_NPU_HAS_AMDXDNA_IOCTL 1
    // `DRM_AMDXDNA_QUERY_RESOURCE_INFO` and its struct were added in Linux 6.19 headers
    #if LINUX_VERSION_CODE >= KERNEL_VERSION(6, 19, 0)
        #define FF_NPU_HAS_AMDXDNA_RESOURCE_INFO 1
    #endif
#endif

static void driverFallbackName(const FFstrbuf* driver, FFstrbuf* name) {
    if (ffStrbufIgnCaseEqualS(driver, "amdxdna")) {
        ffStrbufSetS(name, "AMD XDNA NPU");
    } else if (ffStrbufIgnCaseEqualS(driver, "intel_vpu") || ffStrbufIgnCaseEqualS(driver, "ivpu")) {
        ffStrbufSetS(name, "Intel AI Boost NPU");
    } else if (ffStrbufIgnCaseEqualS(driver, "qaic")) {
        ffStrbufSetS(name, "Qualcomm Cloud AI");
    } else if (ffStrbufIgnCaseEqualS(driver, "habanalabs")) {
        ffStrbufSetS(name, "Habana Gaudi");
    } else {
        ffStrbufSet(name, driver); // raw sysfs driver name as last resort
    }
}

static bool detectAppleAneName(const FFstrbuf* compatible, FFstrbuf* name) {
    if (!ffStrbufStartsWithS(compatible, "apple,t") || !ffCharIsDigit(compatible->chars[7])) {
        return false;
    }

    char* end;
    strtoul(compatible->chars + 7, &end, 10);
    if (!ffStrEquals(end, "-ane")) {
        return false;
    }

    FF_STRBUF_AUTO_DESTROY rootCompatible = ffStrbufCreate();
    if (ffReadFileBuffer("/sys/firmware/devicetree/base/compatible", &rootCompatible)) {
        for (uint32_t offset = 0; offset < rootCompatible.length;) {
            const char* entry = rootCompatible.chars + offset;
            uint32_t endOffset = ffStrbufNextIndexC(&rootCompatible, offset, '\0');
            if (endOffset == rootCompatible.length) break;

            if (ffStrStartsWith(entry, "apple,t") && ffCharIsDigit(entry[7])) {
                unsigned long code = strtoul(entry + 7, &end, 10);
                if (*end == '\0') {
                    const char* socName = code <= UINT32_MAX ? ffCPUAppleCodeToName((uint32_t) code) : nullptr;
                    if (socName) {
                        ffStrbufSetF(name, "%s Neural Engine", socName);
                        return true;
                    }
                    break;
                }
            }
            offset = endOffset + 1;
        }
    }

    ffStrbufSetS(name, "Apple Neural Engine");
    return true;
}

#ifdef FF_NPU_HAS_AMDXDNA_IOCTL
// Query an amdxdna accel device via DRM ioctl, twice:
//   - AIE_METADATA -> cols (the closest thing to a "core count")
//   - RESOURCE_INFO -> npu_clk_max (maximum H-clock, in MHz)
// Opens the device node once; each value is optional and may stay 0 on failure.
static void detectAmdxdnaInfo(const char* accelName, uint32_t* coreCount, uint32_t* frequency) {
    FF_STRBUF_AUTO_DESTROY devPath = ffStrbufCreateF("/dev/accel/%s", accelName);
    FF_AUTO_CLOSE_FD int fd = open(devPath.chars, O_RDONLY | O_CLOEXEC);
    if (fd < 0) {
        FF_DEBUG("  open(%s) failed: %s", devPath.chars, strerror(errno));
        return;
    }

    struct amdxdna_drm_get_info info = {};

    struct amdxdna_drm_query_aie_metadata metadata = {};
    info.param = DRM_AMDXDNA_QUERY_AIE_METADATA;
    info.buffer_size = sizeof(metadata);
    info.buffer = (uint64_t)(uintptr_t) &metadata;
    if (ioctl(fd, DRM_IOCTL_AMDXDNA_GET_INFO, &info) >= 0) {
        *coreCount = metadata.cols;
        FF_DEBUG("  amdxdna AIE geometry: %u cols x %u rows", metadata.cols, metadata.rows);
    } else {
        FF_DEBUG("  DRM_IOCTL_AMDXDNA_GET_INFO(AIE_METADATA) failed: %s", strerror(errno));
    }

    #ifdef FF_NPU_HAS_AMDXDNA_RESOURCE_INFO
    struct amdxdna_drm_get_resource_info resource = {};
    info.param = DRM_AMDXDNA_QUERY_RESOURCE_INFO;
    info.buffer_size = sizeof(resource);
    info.buffer = (uint64_t)(uintptr_t) &resource;
    if (ioctl(fd, DRM_IOCTL_AMDXDNA_GET_INFO, &info) >= 0) {
        if (resource.npu_clk_max <= UINT32_MAX) *frequency = (uint32_t) resource.npu_clk_max;
        FF_DEBUG("  amdxdna max clock: %llu MHz, max TOPS: %llu",
            (unsigned long long) resource.npu_clk_max, (unsigned long long) resource.npu_tops_max);
    } else {
        FF_DEBUG("  DRM_IOCTL_AMDXDNA_GET_INFO(RESOURCE_INFO) failed: %s", strerror(errno));
    }
    #else
    (void) frequency;
    #endif
}
#endif

// Best-effort core/column count. Mainline accel drivers have no unified sysfs ABI for
// this, so try the few names known to appear in vendor/fork kernels; 0 means unknown.
static uint32_t detectCoreCountSysfs(const FFstrbuf* devDir) {
    static const char* candidates[] = {
        "num_cores",
        "num-cores",
        "cores",
        "core_count",
        "column_count",   // AMD XDNA exposes AIE columns rather than "cores"
        "aie_columns",
    };
    uint32_t baseLen = devDir->length;
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    ffStrbufSet(&path, devDir);
    for (size_t i = 0; i < ARRAY_SIZE(candidates); ++i) {
        ffStrbufSubstrBefore(&path, baseLen);
        ffStrbufAppendS(&path, candidates[i]);
        char buffer[32];
        ssize_t n = ffReadFileData(path.chars, sizeof(buffer) - 1, buffer);
        if (n > 0) {
            buffer[n] = '\0';
            uint32_t count = (uint32_t) strtoul(buffer, nullptr, 10);
            if (count > 0) {
                FF_DEBUG("  core count from %s: %u", candidates[i], count);
                return count;
            }
        }
    }
    return 0;
}

static uint32_t detectFrequency(const FFstrbuf* devDir);

// Fill core count and frequency, preferring sysfs and falling back to a driver-specific
// DRM ioctl (amdxdna) for the values sysfs doesn't expose.
static void detectCoreAndFrequency(const FFstrbuf* devDir, const FFstrbuf* driver, const char* accelName,
    uint32_t* coreCount, uint32_t* frequency)
{
    *coreCount = detectCoreCountSysfs(devDir);
    *frequency = detectFrequency(devDir);

    #ifdef FF_NPU_HAS_AMDXDNA_IOCTL
        if (ffStrbufIgnCaseEqualS(driver, "amdxdna")) {
            uint32_t ioCores = 0, ioFreq = 0;
            detectAmdxdnaInfo(accelName, &ioCores, &ioFreq);
            if (*coreCount == 0) *coreCount = ioCores;
            if (*frequency == 0) *frequency = ioFreq;
        }
    #else
        FF_UNUSED(driver, accelName);
    #endif
}

static uint32_t detectFrequency(const FFstrbuf* devDir) {
    // Intel ivpu exposes NPU frequency via sysfs. AMD XDNA frequency comes from a
    // DRM ioctl (see detectAmdxdnaInfo) since its driver has no frequency sysfs node.
    static const char* candidates[] = {
        "npu_max_frequency_mhz",
        "freq/hw_max_freq",
    };
    uint32_t baseLen = devDir->length;
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    ffStrbufSet(&path, devDir);
    for (size_t i = 0; i < ARRAY_SIZE(candidates); ++i) {
        ffStrbufSubstrBefore(&path, baseLen);
        ffStrbufAppendS(&path, candidates[i]);
        char buffer[32];
        ssize_t n = ffReadFileData(path.chars, sizeof(buffer) - 1, buffer);
        if (n > 0) {
            buffer[n] = '\0';
            uint32_t mhz = (uint32_t) strtoul(buffer, nullptr, 10);
            if (mhz > 0) {
                return mhz;
            }
        }
    }
    return 0;
}

const char* ffDetectNpu(FFlist* devices) {
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir("/sys/class/accel");
    if (dirp == nullptr) {
        // No accel subsystem on this kernel: simply no NPU. Not an error worth surfacing.
        FF_DEBUG("opendir(\"/sys/class/accel\") failed: %s", strerror(errno));
        return nullptr;
    }

    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (!ffStrStartsWith(entry->d_name, "accel")) {
            continue;
        }
        if (!ffCharIsDigit(entry->d_name[strlen("accel")])) {
            continue;
        }

        FF_STRBUF_AUTO_DESTROY path = ffStrbufCreateS("/sys/class/accel/");
        ffStrbufAppendS(&path, entry->d_name);
        ffStrbufAppendS(&path, "/device/");
        uint32_t baseLen = path.length;

        FF_DEBUG("Found accel node: %s", entry->d_name);

        FF_STRBUF_AUTO_DESTROY uevent = ffStrbufCreate();
        ffStrbufAppendS(&path, "uevent");
        if (!ffAppendFileBuffer(path.chars, &uevent)) {
            FF_DEBUG("Failed to read %s", path.chars);
        }
        ffStrbufSubstrBefore(&path, baseLen);

        FF_STRBUF_AUTO_DESTROY driver = ffStrbufCreate();
        FF_STRBUF_AUTO_DESTROY ofName = ffStrbufCreate();
        FF_STRBUF_AUTO_DESTROY ofCompatible = ffStrbufCreate();
        ffParsePropLines(uevent.chars, "DRIVER=", &driver);
        ffParsePropLines(uevent.chars, "OF_NAME=", &ofName);
        ffParsePropLines(uevent.chars, "OF_COMPATIBLE_0=", &ofCompatible);
        FF_DEBUG("  uevent: driver=%s ofName=%s ofCompatible=%s",
            driver.length ? driver.chars : "<none>",
            ofName.length ? ofName.chars : "<none>",
            ofCompatible.length ? ofCompatible.chars : "<none>");

        FFNpuDevice* device = FF_LIST_ADD(FFNpuDevice, *devices);
        ffStrbufInit(&device->name);
        device->frequency = 0;
        device->coreCount = 0;

        // 1. Vendor-friendly marketing string straight from sysfs (e.g. "NPU Strix Halo")
        ffStrbufAppendS(&path, "vbnv");
        FF_STRBUF_AUTO_DESTROY vbnv = ffStrbufCreate();
        if (ffAppendFileBuffer(path.chars, &vbnv)) {
            ffStrbufTrimSpace(&vbnv);
            ffStrbufSet(&device->name, &vbnv);
            FF_DEBUG("  name from vbnv: %s", device->name.chars);
        } else {
            FF_DEBUG("  no vbnv at %s", path.chars);
        }
        ffStrbufSubstrBefore(&path, baseLen);

        // 2. DeviceTree compatible / name, 3. driver-derived friendly name
        if (!device->name.length) {
            if (detectAppleAneName(&ofCompatible, &device->name)) {
                FF_DEBUG("  name from Apple SoC: %s", device->name.chars);
            } else if (ofCompatible.length) {
                ffStrbufSet(&device->name, &ofCompatible);
                FF_DEBUG("  name from DeviceTree compatible: %s", device->name.chars);
            } else if (ofName.length) {
                ffStrbufSet(&device->name, &ofName);
                FF_DEBUG("  name from DeviceTree OF_NAME: %s", device->name.chars);
            } else {
                driverFallbackName(&driver, &device->name);
                FF_DEBUG("  name from driver fallback: %s (driver=%s)", device->name.chars, driver.length ? driver.chars : "<none>");
            }
        }

        detectCoreAndFrequency(&path, &driver, entry->d_name, &device->coreCount, &device->frequency);
        FF_DEBUG("  frequency: %u MHz, cores: %u", device->frequency, device->coreCount);
    }

    FF_DEBUG("Detected %u NPU device(s)", devices->length);
    return nullptr;
}
