#include "detection/input/input.h"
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
    FFInputDevice* device = FF_LIST_ADD(FFInputDevice, *results);
    ffStrbufInit(&device->serial);
    ffStrbufInit(&device->name);

    CFStringRef product = IOHIDDeviceGetProperty(value, CFSTR(kIOHIDProductKey));
    ffCfStrGetString(product, &device->name);

    CFStringRef serialNumber = IOHIDDeviceGetProperty(value, CFSTR(kIOHIDSerialNumberKey));
    ffCfStrGetString(serialNumber, &device->serial);
}

const char* ffInputEnumerateDevices(FFlist* devices, FFInputDeviceType type) {
    uint32_t usage;
    switch (type) {
        case FF_INPUT_DEVICE_MOUSE:
            usage = kHIDUsage_GD_Mouse;
            break;
        case FF_INPUT_DEVICE_KEYBOARD:
            usage = kHIDUsage_GD_Keyboard;
            break;
        default:
            return "Invalid input device type";
    }

    FF_CFTYPE_AUTO_RELEASE IOHIDManagerRef manager = IOHIDManagerCreate(kCFAllocatorDefault, kIOHIDOptionsTypeNone);
    if (IOHIDManagerOpen(manager, kIOHIDOptionsTypeNone) != kIOReturnSuccess) {
        FF_DEBUG("IOHIDManagerOpen() failed");
        return "IOHIDManagerOpen() failed";
    }

    // clang-format off
    FF_CFTYPE_AUTO_RELEASE CFDictionaryRef matching = CFDictionaryCreate(kCFAllocatorDefault, (const void**) (CFStringRef[]){
        CFSTR(kIOHIDDeviceUsagePageKey),
        CFSTR(kIOHIDDeviceUsageKey)
    }, (const void**) (CFNumberRef[]) {
        ffCfCreateInt(kHIDPage_GenericDesktop),
        ffCfCreateInt((int) usage)
    }, 2, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    IOHIDManagerSetDeviceMatching(manager, matching);
    // clang-format on

    FF_CFTYPE_AUTO_RELEASE CFSetRef set = IOHIDManagerCopyDevices(manager);
    if (set) {
        CFSetApplyFunction(set, (CFSetApplierFunction) &enumSet, devices);
    }
    IOHIDManagerClose(manager, kIOHIDOptionsTypeNone);

    return nullptr;
}
