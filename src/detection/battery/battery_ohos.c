#include "battery.h"
#include "common/debug.h"

#include <BasicServicesKit/ohbattery_info.h>

// Weak references keep fastfetch startable on OHOS versions that predate API 13.
__attribute__((weak)) int32_t OH_BatteryInfo_GetCapacity();
__attribute__((weak)) BatteryInfo_BatteryPluggedType OH_BatteryInfo_GetPluggedType();

const char* ffDetectBattery(FFBatteryOptions* options, FFlist* results) {
    FF_UNUSED(options);

    if (!OH_BatteryInfo_GetCapacity) {
        FF_DEBUG("OH_BatteryInfo_GetCapacity is unavailable");
        return "OH_BatteryInfo_GetCapacity() is unavailable";
    }

    int32_t capacity = OH_BatteryInfo_GetCapacity();
    if (capacity < 0 || capacity > 100) {
        FF_DEBUG("OH_BatteryInfo_GetCapacity() returned %d", capacity);
        return "OH_BatteryInfo_GetCapacity() failed";
    }

    FFBatteryResult* result = FF_LIST_ADD(FFBatteryResult, *results);
    ffStrbufInit(&result->manufacturer);
    ffStrbufInit(&result->manufactureDate);
    ffStrbufInit(&result->modelName);
    ffStrbufInit(&result->technology);
    ffStrbufInit(&result->serial);
    result->status = FF_BATTERY_STATUS_NONE;
    result->capacity = (double) capacity;
    result->temperature = FF_BATTERY_TEMP_UNSET;
    result->cycleCount = 0;
    result->timeRemaining = -1;

    if (OH_BatteryInfo_GetPluggedType) {
        switch (OH_BatteryInfo_GetPluggedType()) {
            case PLUGGED_TYPE_AC:
                result->status |= FF_BATTERY_STATUS_AC_CONNECTED | FF_BATTERY_STATUS_CHARGING;
                break;
            case PLUGGED_TYPE_USB:
                result->status |= FF_BATTERY_STATUS_USB_CONNECTED | FF_BATTERY_STATUS_CHARGING;
                break;
            case PLUGGED_TYPE_WIRELESS:
                result->status |= FF_BATTERY_STATUS_WIRELESS_CONNECTED | FF_BATTERY_STATUS_CHARGING;
                break;
            case PLUGGED_TYPE_NONE:
                result->status |= FF_BATTERY_STATUS_DISCHARGING;
                break;
            default:
                result->status |= FF_BATTERY_STATUS_UNKNOWN;
                break;
        }
    } else {
        result->status |= FF_BATTERY_STATUS_UNKNOWN;
    }

    FF_DEBUG("OHOS battery: capacity %d%%, status 0x%x", capacity, result->status);
    return nullptr;
}
