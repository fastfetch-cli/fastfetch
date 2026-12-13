#pragma once

#include "fastfetch.h"
#include "modules/powerprofile/option.h"

typedef struct FFPowerProfileResult {
    /// Display-ready profile name, e.g. "Balanced", "Performance", "Power Saver"
    FFstrbuf profile;
    /// Platform API the value came from, e.g. "PowerGetEffectiveOverlayScheme"
    const char* platformApi;
} FFPowerProfileResult;

/// `result` must be initialized by the caller. `platformApi` is left untouched on failure.
const char* ffDetectPowerProfile(FFPowerProfileResult* result);
