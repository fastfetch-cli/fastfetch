#include "battery.h"
#include "common/io.h"
#include "common/strutil.h"
#include "common/debug.h"

#include <dirent.h>
#include <unistd.h>
#include <fcntl.h>

// https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-class-power

// `amountFile` is `charge_now` (µAh) or `energy_now` (µWh), `rateFile` is `current_now` (µA) or `power_now` (µW)
static int32_t calcTimeRemaining(int dfd, const char* amountFile, const char* rateFile, FFstrbuf* buffer) {
    if (!ffReadFileBufferRelative(dfd, amountFile, buffer)) {
        return -1;
    }
    int64_t amount = ffStrbufToSInt(buffer, 0);
    if (amount <= 0 || amount > INT64_MAX / 3600) {
        return -1;
    }

    if (!ffReadFileBufferRelative(dfd, rateFile, buffer)) {
        return -1;
    }
    // Some drivers report a negative rate while discharging
    int64_t rate = ffStrbufToSInt(buffer, 0);
    uint64_t absRate = rate < 0 ? -(uint64_t) rate : (uint64_t) rate;
    if (absRate == 0) {
        return -1;
    }

    uint64_t seconds = (uint64_t) amount * 3600 / absRate;
    return seconds > INT32_MAX ? -1 : (int32_t) seconds;
}

static int32_t getTimeRemaining(int dfd) {
    FF_STRBUF_AUTO_DESTROY buffer = ffStrbufCreate();
    if (ffReadFileBufferRelative(dfd, "time_to_empty_now", &buffer)) {
        return (int32_t) ffStrbufToSInt(&buffer, 0);
    }

    // A battery reports either charge (`charge_*`, `current_now`) or energy (`energy_*`, `power_now`),
    // e.g. the ACPI driver picks one of them based on the unit the firmware uses
    int32_t result = calcTimeRemaining(dfd, "charge_now", "current_now", &buffer);
    if (result < 0) {
        result = calcTimeRemaining(dfd, "energy_now", "power_now", &buffer);
    }
    return result;
}

static bool parseBattery(int dfd, const char* id, FFBatteryOptions* options, FFlist* results, FFBatteryStatus* connectedTypes) {
    FF_STRBUF_AUTO_DESTROY tmpBuffer = ffStrbufCreate();

    {
        char present = '\0';
        if (ffReadFileDataRelative(dfd, "present", 1, &present) && present == '0') {
            FF_DEBUG("Power supply \"%s\": Not present", id);
            return false;
        }
    }

    // scope may not exist or must not be "Device"
    if (ffReadFileBufferRelative(dfd, "scope", &tmpBuffer)) {
        ffStrbufTrimRightSpace(&tmpBuffer);

        FF_DEBUG("Power supply \"%s\": Scope is \"%s\"", id, tmpBuffer.chars);
        if (ffStrbufEqualS(&tmpBuffer, "Device")) {
            return false;
        }
    }

    // type must exist
    if (!ffReadFileBufferRelative(dfd, "type", &tmpBuffer)) {
        FF_DEBUG("Power supply \"%s\": No type file", id);
        return false;
    }
    ffStrbufTrimRightSpace(&tmpBuffer);

    uint8_t supplyStatus = FF_BATTERY_STATUS_NONE;
    if (ffStrbufEqualS(&tmpBuffer, "Mains")) {
        supplyStatus = FF_BATTERY_STATUS_AC_CONNECTED;
    } else if (ffStrbufStartsWithS(&tmpBuffer, "USB") || ffStrbufEqualS(&tmpBuffer, "BrickID")) {
        supplyStatus = FF_BATTERY_STATUS_USB_CONNECTED;
    } else if (ffStrbufEqualS(&tmpBuffer, "Wireless")) {
        supplyStatus = FF_BATTERY_STATUS_WIRELESS_CONNECTED;
    }

    if (supplyStatus != FF_BATTERY_STATUS_NONE) {
        char online = '\0';
        bool onlineConnected = ffReadFileDataRelative(dfd, "online", 1, &online) == 1 && online == '1';
        if (onlineConnected) {
            *connectedTypes |= supplyStatus;
        }
        FF_DEBUG("Power supply \"%s\": Type is \"%s\", Online: %s", id, tmpBuffer.chars, onlineConnected ? "Yes" : "No");
        return false;
    }

    if (!ffStrbufEqualS(&tmpBuffer, "Battery")) {
        FF_DEBUG("Power supply \"%s\": Type is not Battery or a known power source, but \"%s\"", id, tmpBuffer.chars);
        return false;
    }

    // `capacity` must exist
    // This is expensive in my laptop
    if (!ffReadFileBufferRelative(dfd, "capacity", &tmpBuffer)) {
        FF_DEBUG("Battery \"%s\": No capacity file", id);
        return false;
    }

    FFBatteryResult* result = FF_LIST_ADD(FFBatteryResult, *results);
    ffStrbufInit(&result->manufacturer);
    ffStrbufInit(&result->modelName);
    ffStrbufInit(&result->technology);
    ffStrbufInit(&result->serial);
    ffStrbufInit(&result->manufactureDate);
    result->status = FF_BATTERY_STATUS_NONE;
    result->capacity = ffStrbufToDouble(&tmpBuffer, 0);
    result->cycleCount = 0;
    result->temperature = FF_BATTERY_TEMP_UNSET;
    result->timeRemaining = -1;

    // At this point, we have a battery. Try to get as much values as possible.

    if (ffReadFileBufferRelative(dfd, "manufacturer", &result->manufacturer)) {
        ffStrbufTrimRightSpace(&result->manufacturer);
    } else if (ffStrEquals(id, "macsmc-battery")) { // asahi
        ffStrbufSetStatic(&result->manufacturer, "Apple Inc.");
    }

    if (ffReadFileBufferRelative(dfd, "model_name", &result->modelName)) {
        ffStrbufTrimRightSpace(&result->modelName);
    }

    if (ffReadFileBufferRelative(dfd, "technology", &result->technology)) {
        ffStrbufTrimRightSpace(&result->technology);
    }

    if (ffReadFileBufferRelative(dfd, "status", &tmpBuffer)) {
        ffStrbufTrimRightSpace(&tmpBuffer);
    }

    // Unknown, Charging, Discharging, Not charging, Full

    if (ffStrbufEqualS(&tmpBuffer, "Discharging")) {
        result->status |= FF_BATTERY_STATUS_DISCHARGING;
        result->timeRemaining = getTimeRemaining(dfd);
    } else if (ffStrbufEqualS(&tmpBuffer, "Charging")) {
        result->status |= FF_BATTERY_STATUS_CHARGING;
    } else if (ffStrbufEqualS(&tmpBuffer, "Unknown")) {
        result->status |= FF_BATTERY_STATUS_UNKNOWN;
    }

    if (ffReadFileBufferRelative(dfd, "capacity_level", &tmpBuffer)) {
        ffStrbufTrimRightSpace(&tmpBuffer);
        if (ffStrbufEqualS(&tmpBuffer, "Critical")) {
            result->status |= FF_BATTERY_STATUS_CRITICAL;
        }
    }

    if (ffReadFileBufferRelative(dfd, "serial_number", &result->serial)) {
        ffStrbufTrimRightSpace(&result->serial);
    }

    if (ffReadFileBufferRelative(dfd, "cycle_count", &tmpBuffer)) {
        int64_t cycleCount = ffStrbufToSInt(&tmpBuffer, 0);
        result->cycleCount = cycleCount < 0 || cycleCount > UINT32_MAX ? 0 : (uint32_t) cycleCount;
    }

    if (ffReadFileBufferRelative(dfd, "manufacture_year", &tmpBuffer)) {
        int year = (int) ffStrbufToSInt(&tmpBuffer, 0);
        if (year > 0) {
            if (ffReadFileBufferRelative(dfd, "manufacture_month", &tmpBuffer)) {
                int month = (int) ffStrbufToSInt(&tmpBuffer, 0);
                if (month > 0) {
                    if (ffReadFileBufferRelative(dfd, "manufacture_day", &tmpBuffer)) {
                        int day = (int) ffStrbufToSInt(&tmpBuffer, 0);
                        if (day > 0) {
                            ffStrbufSetF(&result->manufactureDate, "%.4d-%.2d-%.2d", year, month, day);
                        }
                    }
                }
            }
        }
    }

    if (options->temp) {
        if (ffReadFileBufferRelative(dfd, "temp", &tmpBuffer)) {
            result->temperature = ffStrbufToDouble(&tmpBuffer, FF_BATTERY_TEMP_UNSET);
            if (result->temperature != FF_BATTERY_TEMP_UNSET) {
                result->temperature /= 10;
            }
        }
    }

    FF_DEBUG("Battery \"%s\": Capacity: %.2f%%, Status: \"%x\", Time Remaining: %d seconds, Temperature: %.1f°C, Cycle Count: %u",
        id,
        result->capacity,
        result->status,
        result->timeRemaining,
        result->temperature,
        result->cycleCount);
    return true;
}

const char* ffDetectBattery(FFBatteryOptions* options, FFlist* results) {
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir("/sys/class/power_supply/");
    if (dirp == nullptr) {
        FF_DEBUG("opendir(\"/sys/class/power_supply/\") failed: %s", strerror(errno));
        return "opendir(\"/sys/class/power_supply/\") == nullptr";
    }

    FFBatteryStatus connectedTypes = 0;

    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (entry->d_name[0] == '.') {
            continue;
        }

        FF_AUTO_CLOSE_FD int dfd = openat(dirfd(dirp), entry->d_name, O_RDONLY | O_CLOEXEC | O_PATH | O_DIRECTORY);
        if (dfd >= 0) {
            parseBattery(dfd, entry->d_name, options, results, &connectedTypes);
        }
    }

    if (connectedTypes) {
        FF_LIST_FOR_EACH (FFBatteryResult, batt, *results) {
            batt->status |= connectedTypes;
        }
    }

    return nullptr;
}
