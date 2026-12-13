#include "powerprofile.h"
#include "common/apple/cf_helpers.h"
#include "common/debug.h"

#import <Foundation/Foundation.h>

#include <IOKit/ps/IOPSKeys.h>
#include <IOKit/ps/IOPowerSources.h>

// `IOPMCopyPMPreferences` and the settings keys inside the dictionary it returns are declared in
// IOPMLibPrivate.h, which is not part of the SDK, and the function is not in IOKit's public stub
// file either, so it is resolved at runtime instead of being linked -- that also keeps the module
// buildable with BINARY_LINK_TYPE=static. What it returns is the dictionary `pmset -g custom`
// prints: one entry per power source ("AC Power" / "Battery Power" / "UPS Power"), each of them a
// dictionary of settings.
[[clang::weak_import]] CFMutableDictionaryRef IOPMCopyPMPreferences(void);

// Keys of the per-power-source dictionary. `LowPowerMode` is the three-way setting on current
// releases -- 0 = Automatic, 1 = Low Power Mode, 2 = High Power Mode -- while releases that only
// knew about Low Power Mode store 0 / 1 there and the separate boolean `HighPowerMode` next to it.
#define FF_POWERPROFILE_KEY_LOW_POWER "LowPowerMode"
#define FF_POWERPROFILE_KEY_HIGH_POWER "HighPowerMode"

// IOPS names the power source with the very strings the preferences are keyed by. Read the state
// of the first source and return the matching preferences key, defaulting to AC.
static CFStringRef activePowerSourceKey(void) {
    // A desktop has no battery, IOPS then lists no source at all, and the machine runs from AC.
    CFStringRef result = CFSTR(kIOPSACPowerValue);

    FF_CFTYPE_AUTO_RELEASE CFTypeRef blob = IOPSCopyPowerSourcesInfo();
    if (!blob) return result;

    FF_CFTYPE_AUTO_RELEASE CFArrayRef sources = IOPSCopyPowerSourcesList(blob);
    if (sources && CFArrayGetCount(sources) > 0) {
        CFDictionaryRef description = IOPSGetPowerSourceDescription(blob, CFArrayGetValueAtIndex(sources, 0));
        if (description) {
            FF_STRBUF_AUTO_DESTROY state = ffStrbufCreate();
            if (ffCfDictGetString(description, CFSTR(kIOPSPowerSourceStateKey), &state) == nullptr &&
                ffStrbufEqualS(&state, kIOPSBatteryPowerValue))
                result = CFSTR(kIOPSBatteryPowerValue);
        }
    }
    return result;
}

// True when the preferences carried a `LowPowerMode` value for the power source in use, which is
// what both the three-way and the older two-flag layout are read from.
static bool readPowerMode(int* outLowPower, int* outHighPower) {
    if (IOPMCopyPMPreferences == nullptr) {
        FF_DEBUG("PowerProfile: IOPMCopyPMPreferences not available");
        return false;
    }

    FF_CFTYPE_AUTO_RELEASE CFMutableDictionaryRef prefs = IOPMCopyPMPreferences();
    if (!prefs) return false;

    CFDictionaryRef sourcePrefs = nullptr;
    if (ffCfDictGetDict(prefs, activePowerSourceKey(), &sourcePrefs) != nullptr) {
        // The machine runs from a source that has no profile of its own. AC is the closest
        // thing there is, and `pmset -g` falls back the same way.
        if (ffCfDictGetDict(prefs, CFSTR(kIOPSACPowerValue), &sourcePrefs) != nullptr) return false;
    }

    *outLowPower = -1;
    *outHighPower = -1;
    ffCfDictGetInt(sourcePrefs, CFSTR(FF_POWERPROFILE_KEY_LOW_POWER), outLowPower);
    // `HighPowerMode` is optional: it is absent on the Macs and releases that do not
    // have the mode at all.
    ffCfDictGetInt(sourcePrefs, CFSTR(FF_POWERPROFILE_KEY_HIGH_POWER), outHighPower);
    if (*outLowPower < 0) return false;

    FF_DEBUG("PowerProfile: LowPowerMode=%d HighPowerMode=%d", *outLowPower, *outHighPower);
    return true;
}

const char* ffDetectPowerProfile(FFPowerProfileResult* result) {
    int lowPower, highPower;
    if (readPowerMode(&lowPower, &highPower)) {
        if (lowPower == 1) {
            ffStrbufSetStatic(&result->profile, "Low Power");
        } else if (lowPower == 2 || (lowPower == 0 && highPower == 1)) {
            ffStrbufSetStatic(&result->profile, "High Power");
        } else if (lowPower == 0) {
            ffStrbufSetStatic(&result->profile, "Automatic");
        } else {
            // A value newer than the three known modes is printed as-is instead of being guessed.
            ffStrbufSetF(&result->profile, "Unknown (%d)", lowPower);
        }
        result->platformApi = "IOPMCopyPMPreferences";
        return nullptr;
    }

    // macOS 12 Monterey introduced Low Power Mode and `isLowPowerModeEnabled` with it. It is the
    // only public getter, and it cannot tell Automatic from High Power, so it is only used when the
    // preferences are unreadable. `@available` is a runtime check, so a build targeting an older
    // deployment still runs on those releases instead of sending a selector the OS does not know.
    if (@available(macOS 12.0, *)) {
        bool enabled = NSProcessInfo.processInfo.isLowPowerModeEnabled;
        ffStrbufSetStatic(&result->profile, enabled ? "Low Power" : "Automatic");
        result->platformApi = "NSProcessInfo";
        FF_DEBUG("PowerProfile: low power mode is %s", enabled ? "enabled" : "disabled");
        return nullptr;
    }

    return "Reading the power mode requires macOS 12 or newer";
}
