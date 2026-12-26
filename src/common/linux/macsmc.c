#include "macsmc.h"
#include "common/io.h"
#include "common/strutil.h"

#include <float.h>

static bool isCpuLabel(const char* label) {
    if (*label != 'E' && *label != 'P') {
        return false;
    }
    ++label;
    while (ffCharIsDigit(*label)) {
        ++label;
    }
    return ffStrStartsWith(label, "-cluster ");
}

double ffMacsmcDetectTemperature(const char* hwmonPath, bool gpu) {
    FF_AUTO_CLOSE_DIR DIR* hwmons = opendir(hwmonPath);
    if (!hwmons) {
        return -DBL_MAX;
    }

    int64_t total = 0;
    uint32_t count = 0;
    FF_STRBUF_AUTO_DESTROY buffer = ffStrbufCreate();
    struct dirent* hwmon;
    while ((hwmon = readdir(hwmons)) != nullptr) {
        if (!ffStrStartsWith(hwmon->d_name, "hwmon")) {
            continue;
        }

        // Ownership of fd transfers to sensors once fdopendir succeeds
        int fd = openat(dirfd(hwmons), hwmon->d_name, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
        if (fd < 0) {
            continue;
        }
        FF_AUTO_CLOSE_DIR DIR* sensors = fdopendir(fd);
        if (!sensors) {
            close(fd);
            continue;
        }
        if (!ffReadFileBufferRelative(fd, "name", &buffer)) {
            continue;
        }
        ffStrbufTrimRightSpace(&buffer);
        if (!ffStrbufEqualS(&buffer, "macsmc_hwmon")) {
            continue;
        }
        struct dirent* sensor;
        while ((sensor = readdir(sensors)) != nullptr) {
            if (!ffStrStartsWith(sensor->d_name, "temp") || !ffCharIsDigit(sensor->d_name[4])) {
                continue;
            }
            const char* suffix = sensor->d_name + 4;
            while (ffCharIsDigit(*suffix)) {
                ++suffix;
            }
            if (!ffStrEquals(suffix, "_label") || !ffReadFileBufferRelative(dirfd(sensors), sensor->d_name, &buffer)) {
                continue;
            }
            if (gpu ? !ffStrbufStartsWithS(&buffer, "GPU ") : !isCpuLabel(buffer.chars)) {
                continue;
            }

            FF_STRBUF_AUTO_DESTROY input = ffStrbufCreateNS((uint32_t) (suffix - sensor->d_name), sensor->d_name);
            ffStrbufAppendS(&input, "_input");
            if (!ffReadFileBufferRelative(fd, input.chars, &buffer)) {
                continue;
            }
            ffStrbufTrimRightSpace(&buffer);

            total += ffStrbufToSInt(&buffer, 0);
            ++count;
        }
    }
    return count ? (double) total / (1000.0 * count) : -DBL_MAX;
}
