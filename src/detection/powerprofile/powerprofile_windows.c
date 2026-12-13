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
// install): a module that prints one plan in English and the next in Chinese is not a stable
// output.
static const GUID GUID_SCHEME_BALANCED = { 0x381b4222, 0xf694, 0x41f0, { 0x96, 0x85, 0xff, 0x5b, 0xb2, 0x60, 0xdf, 0x2e } };
static const GUID GUID_SCHEME_HIGH_PERFORMANCE = { 0x8c5e7fda, 0xe8bf, 0x4a96, { 0x9a, 0x85, 0xa6, 0xe2, 0x3a, 0x8c, 0x63, 0x5c } };
static const GUID GUID_SCHEME_POWER_SAVER = { 0xa1841308, 0x3541, 0x4fab, { 0xbc, 0x81, 0xf7, 0x15, 0x56, 0xf2, 0x0b, 0x4a } };

// Power overlay modes introduced with Windows 10 1709 and surfaced in Settings as
// "Best power efficiency" / "Balanced" / "Best performance".
static const GUID GUID_OVERLAY_BEST_EFFICIENCY = { 0x961cc777, 0x2547, 0x4f9d, { 0x81, 0x74, 0x7d, 0x86, 0x18, 0x1b, 0x8a, 0x7a } };
static const GUID GUID_OVERLAY_BETTER_PERFORMANCE = { 0x3af9b8d9, 0x7c97, 0x431d, { 0xad, 0x78, 0x34, 0xa8, 0xbf, 0xea, 0x43, 0x9f } };
static const GUID GUID_OVERLAY_BEST_PERFORMANCE = { 0xded574b5, 0x45a0, 0x4f42, { 0x87, 0x37, 0x46, 0x34, 0x5c, 0x09, 0xc2, 0x38 } };

// What `PowerGetEffectiveOverlayScheme` reports when no overlay is in effect. It is returned with
// ERROR_SUCCESS, so the null GUID has to be told apart from the three modes above explicitly.
// mingw only spells `GUID_NULL` in ks.h, a kernel-streaming header that has no business here, so
// the all-zero GUID is defined locally instead.
static const GUID GUID_OVERLAY_NONE = { 0 };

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
    if (IsEqualGUID(guid, &GUID_OVERLAY_BETTER_PERFORMANCE)) return "Balanced";
    if (IsEqualGUID(guid, &GUID_OVERLAY_BEST_PERFORMANCE)) return "Best Performance";
    // An OEM overlay is not one of the three Microsoft modes; it is dropped so that the module
    // falls back to the plan below instead of printing a GUID nobody can read.
    return nullptr;
}

const char* ffDetectPowerProfile(FFPowerProfileResult* result) {
    // These getters are not kernel queries. powrprof binds an `ncalrpc` endpoint named "umpo"
    // and issues an ALPC call into the Power service (svchost -k DcomLaunch), keeping the
    // binding handle in its own data section. Unloading the DLL therefore throws the binding
    // away and the next call pays for endpoint resolution again
    FF_LIBRARY_LOAD(powrprof, "dlopen powrprof failed", "powrprof" FF_LIBRARY_EXTENSION, -1)

    // Windows 10 1709+ replaced the user-facing power plan with the power overlay: Settings only
    // offers "Best power efficiency" / "Balanced" / "Best performance", and the plan underneath
    // stays whatever it was. That is the value the user actually picked, so it is asked for first.
    auto getOverlay = (FnPowerGetEffectiveOverlayScheme) dlsym(powrprof, "PowerGetEffectiveOverlayScheme");
    if (getOverlay) {
        GUID overlayGuid = {};
        DWORD status = getOverlay(&overlayGuid);
        if (status != ERROR_SUCCESS) {
            FF_DEBUG("PowerProfile: PowerGetEffectiveOverlayScheme failed with %lu", status);
        } else if (IsEqualGUID(&overlayGuid, &GUID_OVERLAY_NONE)) {
            // Machines that never moved the Settings slider -- a plain desktop has no slider at all
            // -- report success and the null GUID. The plan below is the only value there is.
            FF_DEBUG("PowerProfile: no power overlay in effect");
        } else {
            const char* display = overlayToDisplay(&overlayGuid);
            if (display) {
                ffStrbufSetStatic(&result->profile, display);
                result->platformApi = "PowerGetEffectiveOverlayScheme";
                FF_DEBUG("PowerProfile: effective overlay is %s", display);
                return nullptr;
            }
            FF_DEBUG("PowerProfile: effective overlay is not a known mode");
        }
    }

    // Fallback for Windows 10 1703 and older, and for the systems where the overlay is an OEM
    // one: only the active power plan exists there.
    FF_LIBRARY_LOAD_SYMBOL(powrprof, PowerGetActiveScheme, "dlsym PowerGetActiveScheme failed");

    // NULL selects the active scheme of the current user, which is what a terminal reports.
    GUID* schemeGuid = nullptr;
    DWORD status = ffPowerGetActiveScheme(nullptr, &schemeGuid);
    if (status != ERROR_SUCCESS || schemeGuid == nullptr) {
        FF_DEBUG("PowerProfile: PowerGetActiveScheme failed with %lu", status);
        return "PowerGetActiveScheme failed";
    }

    // The GUID is allocated by powrprof with LocalAlloc and is owned by the caller. It is only
    // read here, so it is copied out before being freed.
    GUID activeScheme = *schemeGuid;
    LocalFree(schemeGuid);

    ffStrbufSetStatic(&result->profile, schemeToDisplay(&activeScheme));
    result->platformApi = "PowerGetActiveScheme";
    FF_DEBUG("PowerProfile: active scheme is %s", result->profile.chars);
    return nullptr;
}
