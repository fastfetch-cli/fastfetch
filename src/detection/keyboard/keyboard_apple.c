#include "keyboard.h"
#include "common/apple/cf_helpers.h"
#include "common/debug.h"
#include "common/mallocHelper.h"

#include <IOKit/IOKitLib.h>
#if __has_include(<IOKit/hid/IOHIDLib.h>)
    #include <IOKit/hid/IOHIDLib.h>
#else
    #include "common/apple/iohid_compat.h"
#endif

static void enumSet(IOHIDDeviceRef value, FFlist* results) {
    FFKeyboardDevice* device = FF_LIST_ADD(FFKeyboardDevice, *results);
    ffStrbufInit(&device->serial);
    ffStrbufInit(&device->name);

    CFStringRef product = IOHIDDeviceGetProperty(value, CFSTR(kIOHIDProductKey));
    ffCfStrGetString(product, &device->name);

    CFStringRef serialNumber = IOHIDDeviceGetProperty(value, CFSTR(kIOHIDSerialNumberKey));
    ffCfStrGetString(serialNumber, &device->serial);
}

const char* ffDetectKeyboard(FFlist* devices /* List of FFKeyboardDevice */) {
    FF_CFTYPE_AUTO_RELEASE IOHIDManagerRef manager = IOHIDManagerCreate(kCFAllocatorDefault, kIOHIDOptionsTypeNone);
    if (IOHIDManagerOpen(manager, kIOHIDOptionsTypeNone) != kIOReturnSuccess) {
        FF_DEBUG("IOHIDManagerOpen() failed");
        return "IOHIDManagerOpen() failed";
    }

    FF_CFTYPE_AUTO_RELEASE CFDictionaryRef matching1 = CFDictionaryCreate(kCFAllocatorDefault, (const void**) (CFStringRef[]) { CFSTR(kIOHIDDeviceUsagePageKey), CFSTR(kIOHIDDeviceUsageKey) }, (const void**) (CFNumberRef[]) { ffCfCreateInt(kHIDPage_GenericDesktop), ffCfCreateInt(kHIDUsage_GD_Keyboard) }, 2, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    IOHIDManagerSetDeviceMatching(manager, matching1);

    FF_CFTYPE_AUTO_RELEASE CFSetRef set = IOHIDManagerCopyDevices(manager);
    if (set) {
        CFSetApplyFunction(set, (CFSetApplierFunction) &enumSet, devices);
    }
    IOHIDManagerClose(manager, kIOHIDOptionsTypeNone);

    return nullptr;
}
