#include "host.h"
#include "common/apple/cf_helpers.h"
#include "common/apple/mobilegestalt.h"
#include "common/debug.h"
#include "common/sysctl.h"

#if __has_include(<IOKit/IOKitLib.h>) // The tvOS SDK ships no IOKit
    #include <IOKit/IOKitLib.h>
#endif

// MobileGestalt answers "marketing-name" with the full model name on iPhone and iPad ("iPad Pro
// (10.5-inch)"), but with a bare "Apple TV" on every Apple TV
// https://support.apple.com/en-us/101605
static const char* getAppleTVProductName(const FFstrbuf* hwMachine) {
    if (ffStrbufEqualS(hwMachine, "AppleTV5,3")) {
        return "Apple TV HD";
    }
    if (ffStrbufEqualS(hwMachine, "AppleTV6,2")) {
        return "Apple TV 4K";
    }
    if (ffStrbufEqualS(hwMachine, "AppleTV11,1")) {
        return "Apple TV 4K (2nd generation)";
    }
    if (ffStrbufEqualS(hwMachine, "AppleTV14,1")) {
        return "Apple TV 4K (3rd generation)";
    }
    return nullptr;
}

const char* ffDetectHost(FFHostResult* host) {
    // hw.machine is the product identifier (iPad7,3) on iOS; hw.model is the board (J207AP)
    const char* error = ffSysctlGetString("hw.machine", &host->family);
    if (error) {
        FF_DEBUG("sysctl(hw.machine) failed: %s", error);
        return error;
    }

    const char* name = getAppleTVProductName(&host->family);
    if (name) {
        ffStrbufSetStatic(&host->name, name);
    } else if ((error = ffMGGetString(CFSTR("marketing-name"), &host->name))) {
        FF_DEBUG("MGCopyAnswer(marketing-name) failed: %s", error);
    }
    if (host->name.length == 0) {
        ffStrbufSet(&host->name, &host->family);
    }

    ffStrbufSetStatic(&host->vendor, "Apple Inc.");
    ffMGGetString(CFSTR("SerialNumber"), &host->serial);

    // The part number Settings > General > About shows as the model number, e.g. MQDT2CH/A
    if (ffMGGetString(CFSTR("ModelNumber"), &host->sku) == nullptr && host->sku.length > 0) {
        FF_STRBUF_AUTO_DESTROY region = ffStrbufCreate();
        if (ffMGGetString(CFSTR("RegionInfo"), &region) == nullptr) {
            ffStrbufAppend(&host->sku, &region);
        }
    }

    #if __has_include(<IOKit/IOKitLib.h>) // The tvOS SDK ships no IOKit
    // MobileGestalt has no UUID; macOS reads IOPlatformUUID from the same IORegistry entry
    FF_IOOBJECT_AUTO_RELEASE io_registry_entry_t registryEntry = IOServiceGetMatchingService(MACH_PORT_NULL, IOServiceMatching("IOPlatformExpertDevice"));
    if (registryEntry) {
        FF_CFTYPE_AUTO_RELEASE CFStringRef uuid = IORegistryEntryCreateCFProperty(registryEntry, CFSTR(kIOPlatformUUIDKey), kCFAllocatorDefault, kNilOptions);
        if (uuid) {
            ffCfStrGetString(uuid, &host->uuid);
        }
    }
    #endif

    return nullptr;
}
