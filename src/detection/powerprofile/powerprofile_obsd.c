#include "powerprofile.h"
#include "common/debug.h"
#include "common/strutil.h"
#include "common/sysctl.h"

// https://man.openbsd.org/sysctl.2 -- HW_PERFPOLICY, HW_SETPERF
const char* ffDetectPowerProfile(FFPowerProfileResult* result) {
    const char* error = ffSysctlGetString(CTL_HW, HW_PERFPOLICY, &result->profile);
    if (error) {
        FF_DEBUG("sysctl(hw.perfpolicy) failed: %s", error);
        return "sysctl(hw.perfpolicy) failed";
    }
    FF_DEBUG("PowerProfile: hw.perfpolicy is \"%s\"", result->profile.chars);

    if (ffStrbufEqualS(&result->profile, "high")) {
        ffStrbufSetStatic(&result->profile, "High Performance");
    } else if (ffStrbufEqualS(&result->profile, "auto")) {
        ffStrbufSetStatic(&result->profile, "Automatic");
    } else if (ffStrbufEqualS(&result->profile, "manual")) {
        // "manual" on its own says nothing: hw.setperf is the setting behind it, and it is only
        // writable while the policy is manual.
        int setperf = ffSysctlGetInt(CTL_HW, HW_SETPERF, -1);
        if (setperf >= 0) {
            ffStrbufSetF(&result->profile, "Manual (%d%%)", setperf);
        } else {
            ffStrbufSetStatic(&result->profile, "Manual");
        }
    }
    // An unknown policy keeps the value that was read instead of getting an invented label.

    result->platformApi = "hw.perfpolicy";
    return nullptr;
}
