#include "powerprofile.h"
#include "common/debug.h"

#import <Foundation/Foundation.h>

const char* ffDetectPowerProfile(FFPowerProfileResult* result) {
    // macOS 12 Monterey introduced Low Power Mode. `@available` is a runtime check, so a build
    // targeting an older deployment still runs on those releases and reports the error below
    // instead of sending a selector the OS does not implement.
    if (@available(macOS 12.0, *)) {
        bool enabled = NSProcessInfo.processInfo.isLowPowerModeEnabled;
        ffStrbufSetStatic(&result->profile, enabled ? "Low Power" : "Automatic");
        result->platformApi = "Low Power Mode";
        FF_DEBUG("PowerProfile: low power mode is %s", enabled ? "enabled" : "disabled");
        return nullptr;
    }

    return "Low Power Mode requires macOS 12 or newer";
}
