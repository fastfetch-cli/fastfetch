#include "powerprofile.h"
#include "common/debug.h"
#include "common/library.h"

#include <windows.h>
#include <powrprof.h>

// `PowerGetEffectiveOverlayScheme` (Windows 10 1709+) is not in mingw's powrprof.h, and every
// entry point is resolved with dlsym anyway so that BINARY_LINK_TYPE=dlopen does not grow a link
// dependency on powrprof, so it is the only one declared by hand.
typedef DWORD(WINAPI* FnPowerGetEffectiveOverlayScheme)(GUID*);

// The three built-in plans. They are identified by GUID rather than by the name
// `PowerReadFriendlyName` would return, because that name is localized ("平衡" on a Chinese
// install): a module that prints one plan in English when an overlay is set and the next in
// Chinese when none is set is not a stable output.
static const GUID GUID_SCHEME_BALANCED = { 0x381b4222, 0xf694, 0x41f0, { 0x96, 0x85, 0xff, 0x5b, 0xb2, 0x60, 0xdf, 0x2e } };
static const GUID GUID_SCHEME_HIGH_PERFORMANCE = { 0x8c5e7fda, 0xe8bf, 0x4a96, { 0x9a, 0x85, 0xa6, 0xe2, 0x3a, 0x8c, 0x63, 0x5c } };
static const GUID GUID_SCHEME_POWER_SAVER = { 0xa1841308, 0x3541, 0x4fab, { 0xbc, 0x81, 0xf7, 0x15, 0x56, 0xf2, 0x0b, 0x4a } };

// Power overlay modes introduced with Windows 10 1709 and surfaced in Settings as
// "Best power efficiency" / "Balanced" / "Best performance".
static const GUID GUID_OVERLAY_BEST_EFFICIENCY = { 0x961cc777, 0x2547, 0x4f9d, { 0x81, 0x74, 0x7d, 0x86, 0x18, 0x1b, 0x8a, 0x7a } };
static const GUID GUID_OVERLAY_BETTER_PERFORMANCE = { 0x3af9b8d9, 0x7c97, 0x431d, { 0xad, 0x78, 0x34, 0xa8, 0xbf, 0xea, 0x43, 0x9f } };
static const GUID GUID_OVERLAY_BEST_PERFORMANCE = { 0xded574b5, 0x45a0, 0x4f42, { 0x87, 0x37, 0x46, 0x34, 0x5c, 0x09, 0xc2, 0x38 } };

static const char* schemeToDisplay(const GUID* guid) {
    if (IsEqualGUID(guid, &GUID_SCHEME_BALANCED)) return "Balanced";
    if (IsEqualGUID(guid, &GUID_SCHEME_HIGH_PERFORMANCE)) return "High Performance";
    if (IsEqualGUID(guid, &GUID_SCHEME_POWER_SAVER)) return "Power Saver";
    // A plan created with `powercfg -duplicatescheme`. Its user-given name can be in any
    // language, so it is reported as Custom instead of being echoed back as-is.
    return "Custom";
}

static const char* overlayToDisplay(const GUID* guid) {
    if (IsEqualGUID(guid, &GUID_OVERLAY_BEST_EFFICIENCY)) return "Best Power Efficiency";
    if (IsEqualGUID(guid, &GUID_OVERLAY_BETTER_PERFORMANCE)) return "Better Performance";
    if (IsEqualGUID(guid, &GUID_OVERLAY_BEST_PERFORMANCE)) return "Best Performance";
    // An OEM overlay is not one of the three Microsoft modes; dropping it keeps the module
    // from printing a GUID nobody can read.
    return nullptr;
}

const char* ffDetectPowerProfile(FFPowerProfileResult* result) {
    // These getters are not kernel queries. powrprof binds an `ncalrpc` endpoint named "umpo"
    // and issues an ALPC call into the Power service (svchost -k DcomLaunch), keeping the
    // binding handle in its own data section. Unloading the DLL therefore throws the binding
    // away and the next call pays for endpoint resolution again
    FF_LIBRARY_LOAD(powrprof, "dlopen powrprof failed", "powrprof" FF_LIBRARY_EXTENSION, -1)
    FF_LIBRARY_LOAD_SYMBOL(powrprof, PowerGetActiveScheme, "dlsym PowerGetActiveScheme failed");

    // NULL selects the active scheme of the current user, which is what a terminal reports.
    GUID* schemeGuid = nullptr;
    DWORD status = ffPowerGetActiveScheme(nullptr, &schemeGuid);
    if (status != ERROR_SUCCESS || schemeGuid == nullptr) {
        FF_DEBUG("PowerProfile: PowerGetActiveScheme failed with %lu", status);
        return "PowerGetActiveScheme failed";
    }

    // The GUID is allocated by powrprof with LocalAlloc and is owned by the caller. Copy it out
    // before freeing, since the value is still needed to tell whether this is the stock plan.
    GUID activeScheme = *schemeGuid;
    LocalFree(schemeGuid);

    ffStrbufSetStatic(&result->scheme, schemeToDisplay(&activeScheme));

    bool usedOverlay = false;
    // Windows 10 1709+ exports this; earlier systems simply have no overlay to report.
    auto getOverlay = (FnPowerGetEffectiveOverlayScheme) dlsym(powrprof, "PowerGetEffectiveOverlayScheme");
    if (getOverlay) {
        GUID overlayGuid = {};
        if (getOverlay(&overlayGuid) == ERROR_SUCCESS) {
            const char* display = overlayToDisplay(&overlayGuid);
            if (display) {
                ffStrbufSetStatic(&result->overlay, display);
                FF_DEBUG("PowerProfile: effective overlay is %s", display);
            } else {
                FF_DEBUG("PowerProfile: effective overlay is not a known mode");
            }
        }
    }

    // Windows 11 keeps the plan and the power mode separate, and every mode runs on top of the
    // stock "Balanced" plan -- printing "Balanced (Best Performance)" would just be noise.
    if (result->overlay.length > 0 && IsEqualGUID(&activeScheme, &GUID_SCHEME_BALANCED)) {
        ffStrbufSet(&result->profile, &result->overlay);
        usedOverlay = true;
    } else if (result->overlay.length > 0) {
        ffStrbufSetF(&result->profile, "%s (%s)", result->scheme.chars, result->overlay.chars);
        usedOverlay = true;
    } else {
        ffStrbufSet(&result->profile, &result->scheme);
    }

    result->source = usedOverlay ? "Power overlay" : "Power scheme";
    return nullptr;
}
