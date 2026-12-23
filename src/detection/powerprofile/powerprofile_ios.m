#include "powerprofile.h"

#import <Foundation/Foundation.h>

// iOS and tvOS have no IOPMCopyPMPreferences (nor the IOKit headers it lives in), and the public
// NSProcessInfo getter is the only API that reports Low Power Mode on them.
const char* ffDetectPowerProfile(FFPowerProfileResult* result) {
    bool enabled = NSProcessInfo.processInfo.isLowPowerModeEnabled;
    ffStrbufSetStatic(&result->profile, enabled ? "Low Power" : "Automatic");
    result->platformApi = "NSProcessInfo";
    return nullptr;
}
