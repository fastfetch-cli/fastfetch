#include "fastfetch.h"
#include "battery.h"
#include "common/debug.h"
#include "common/apple/cf_helpers.h"

#include <IOKit/IOKitLib.h>

// The iOS SDK ships IOKitLib.h but none of the IOKit/pwr_mgt headers, so the keys are spelled out.
// They are those of IOPM.h; the battery is published by the PMU driver (AppleARMPMUCharger), not
// by AppleSmartBattery as on a Mac, but carries the same IOPMPowerSource properties.
const char* ffDetectBattery(FFBatteryOptions* options, FFlist* results) {
    FF_IOOBJECT_AUTO_RELEASE io_iterator_t iterator = IO_OBJECT_NULL;
    if (IOServiceGetMatchingServices(MACH_PORT_NULL, IOServiceMatching("IOPMPowerSource"), &iterator) != kIOReturnSuccess) {
        FF_DEBUG("IOServiceGetMatchingServices() failed");
        return "IOServiceGetMatchingServices() failed";
    }

    io_registry_entry_t registryEntry;
    while ((registryEntry = IOIteratorNext(iterator)) != IO_OBJECT_NULL) {
        FF_IOOBJECT_AUTO_RELEASE io_registry_entry_t entryBattery = registryEntry;
        FF_CFTYPE_AUTO_RELEASE CFMutableDictionaryRef properties = nullptr;
        if (IORegistryEntryCreateCFProperties(entryBattery, &properties, kCFAllocatorDefault, kNilOptions) != kIOReturnSuccess) {
            continue;
        }

        bool boolValue;
        if (ffCfDictGetBool(properties, CFSTR("BatteryInstalled"), &boolValue) != nullptr || !boolValue) {
            continue; // The PMU of an Apple TV publishes a power source too, just without a battery
        }

        int currentCapacity, maxCapacity;

        // Both are percentages on iOS: MaxCapacity is always 100
        if (ffCfDictGetInt(properties, CFSTR("MaxCapacity"), &maxCapacity) != nullptr || maxCapacity <= 0) {
            continue;
        }

        if (ffCfDictGetInt(properties, CFSTR("CurrentCapacity"), &currentCapacity) != nullptr || currentCapacity < 0) {
            continue;
        }

        FFBatteryResult* battery = FF_LIST_ADD(FFBatteryResult, *results);
        battery->temperature = FF_BATTERY_TEMP_UNSET;
        ffStrbufInit(&battery->manufacturer);
        ffStrbufInit(&battery->modelName);
        ffStrbufInit(&battery->serial);
        ffStrbufInit(&battery->technology);
        ffStrbufInit(&battery->manufactureDate);
        battery->status = FF_BATTERY_STATUS_NONE;
        battery->capacity = currentCapacity * 100.0 / maxCapacity;
        battery->cycleCount = 0;
        battery->timeRemaining = -1;

        ffCfDictGetString(properties, CFSTR("Serial"), &battery->serial);

        if (!ffCfDictGetBool(properties, CFSTR("built-in"), &boolValue) && boolValue) {
            // `Manufacturer` is a one-letter cell vendor code and `Model` its cell id, neither of
            // which means anything outside Apple
            ffStrbufAppendS(&battery->manufacturer, "Apple Inc.");
            ffStrbufAppendS(&battery->technology, "Lithium");
            ffStrbufAppendS(&battery->modelName, "Built-in");
        }

        int32_t cycleCount = 0;
        ffCfDictGetInt(properties, CFSTR("CycleCount"), &cycleCount);
        battery->cycleCount = cycleCount < 0 ? 0 : (uint32_t) cycleCount;

        if (ffCfDictGetBool(properties, CFSTR("ExternalConnected"), &boolValue) == nullptr) {
            if (boolValue) {
                battery->status |= FF_BATTERY_STATUS_AC_CONNECTED;
            } else {
                battery->status |= FF_BATTERY_STATUS_DISCHARGING;
            }
        }
        if (ffCfDictGetBool(properties, CFSTR("IsCharging"), &boolValue) == nullptr && boolValue) {
            battery->status |= FF_BATTERY_STATUS_CHARGING;
        }
        if (ffCfDictGetBool(properties, CFSTR("AtCriticalLevel"), &boolValue) == nullptr && boolValue) {
            battery->status |= FF_BATTERY_STATUS_CRITICAL;
        }

        if (options->temp) {
            // Hundredths of a degree Celsius, where a Mac reports tenths of a kelvin: 3220 on a
            // charging iPad, which would be 48.9 °C read the Mac way
            int64_t temp;
            if (!ffCfDictGetInt64(properties, CFSTR("Temperature"), &temp)) {
                battery->temperature = (double) temp / 100;
            }
        }
    }

    return nullptr;
}
