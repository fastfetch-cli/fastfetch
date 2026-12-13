#pragma once

#include "fastfetch.h"
#include "modules/powerprofile/option.h"

typedef struct FFPowerProfileResult {
    /// Display-ready profile name, e.g. "Balanced", "Performance", "Power Saver"
    FFstrbuf profile;
    /// Windows: friendly name of the active power scheme, empty elsewhere
    FFstrbuf scheme;
    /// Windows: effective power overlay, e.g. "Best Performance", empty elsewhere
    FFstrbuf overlay;
    /// Where the value came from, e.g. "ACPI platform_profile"
    const char* source;
} FFPowerProfileResult;

/// `result` must be initialized by the caller. `source` is left untouched on failure.
const char* ffDetectPowerProfile(FFPowerProfileResult* result);
