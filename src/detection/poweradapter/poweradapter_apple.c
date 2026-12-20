#include "fastfetch.h"
#include "poweradapter.h"
#include "common/apple/cf_helpers.h"

#if __has_include(<IOKit/ps/IOPowerSources.h>)
    #include <IOKit/ps/IOPowerSources.h>
    #include <IOKit/ps/IOPSKeys.h>
#else
    // The iOS SDK ships no IOKit.ps headers; the function and keys are the same as on macOS.
    [[clang::weak_import]] extern CFDictionaryRef IOPSCopyExternalPowerAdapterDetails(void);
    #define kIOPSNameKey "Name"
    #define kIOPSPowerAdapterIDKey "AdapterID"
    #define kIOPSPowerAdapterWattsKey "Watts"
    #define kIOPSPowerAdapterSerialNumberKey "SerialNumber"
#endif

const char* ffDetectPowerAdapter(FFlist* results) {
    FF_CFTYPE_AUTO_RELEASE CFDictionaryRef details = IOPSCopyExternalPowerAdapterDetails();
    if (details && CFDictionaryContainsKey(details, CFSTR(kIOPSPowerAdapterWattsKey))) {
        FFPowerAdapterResult* adapter = FF_LIST_ADD(FFPowerAdapterResult, *results);

        ffStrbufInit(&adapter->name);
        ffStrbufInit(&adapter->description);
        ffStrbufInit(&adapter->manufacturer);
        ffStrbufInit(&adapter->modelName);
        ffStrbufInit(&adapter->serial);
        adapter->watts = 0;

        ffCfDictGetString(details, CFSTR(kIOPSNameKey), &adapter->name);
        if (ffCfDictGetString(details, CFSTR("Model"), &adapter->modelName) != nullptr) {
            int adapterId;
            if (ffCfDictGetInt(details, CFSTR(kIOPSPowerAdapterIDKey), &adapterId) == 0) {
                ffStrbufSetF(&adapter->modelName, "%d", adapterId);
            }
        }
        ffCfDictGetString(details, CFSTR("Manufacturer"), &adapter->manufacturer);
        ffCfDictGetString(details, CFSTR("Description"), &adapter->description);
        if (ffCfDictGetString(details, CFSTR("SerialString"), &adapter->serial) != nullptr) {
            int serialNumber;
            if (ffCfDictGetInt(details, CFSTR(kIOPSPowerAdapterSerialNumberKey), &serialNumber) == 0) {
                ffStrbufSetF(&adapter->serial, "%X", serialNumber);
            }
        }
        ffCfDictGetInt(details, CFSTR(kIOPSPowerAdapterWattsKey), &adapter->watts);
    }

    return nullptr;
}
