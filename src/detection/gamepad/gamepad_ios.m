#include "gamepad.h"
#include "common/apple/cf_helpers.h"

#import <Foundation/Foundation.h>
#import <GameController/GameController.h>

#if __has_include(<IOKit/hid/IOHIDLib.h>)
    #include <IOKit/hid/IOHIDLib.h>
#else
    #include "common/apple/iohid_compat.h"
#endif

#include <math.h>

// iOS presents gamepads through two overlapping views, like macOS:
//
// * `IOHIDManager` sees every HID joystick or gamepad, including third-party pads, and carries the
//   manufacturer, product and serial number.
// * `GCController` is GameController framework's view of the pads Apple supports. Its public
//   surface only has display strings, plus the battery level (iOS 14+).
//
// `+[GCController supportsHIDDevice:]`, which macOS uses to tell whether a pad is already in the
// GameController list, is unavailable on iOS. A pad the framework describes still reports its
// transport address through the private `identifier` property, so the two lists are joined on the
// serial instead: entries the framework contributed are added first and the matching HID device
// is skipped when the IOHID pass reaches it.
//
// `GCController.controllers` is populated by a private manager that only answers after the run
// loop has been pumped; a command line tool never activates, so the list may stay empty without
// the wait below. The wait is only paid when IOHID actually sees a pad.
#define GAMEPAD_GAMECONTROLLER_TIMEOUT_SECONDS 0.05

@interface GCController()
    @property (readonly, nonatomic) NSString* identifier;
@end

// `LOGICAL_DEVICE(5c-52-1e-88-7e-70)` -> `5c-52-1e-88-7e-70`. Anything without a parenthesised
// part is rejected rather than guessed at, because the wrapper is private formatting.
static bool extractIdentityToken(NSString* identifier, FFstrbuf* result) {
    if (![identifier isKindOfClass:NSString.class]) {
        return false;
    }
    NSRange open = [identifier rangeOfString:@"("];
    if (open.location == NSNotFound) {
        return false;
    }
    NSRange close = [identifier rangeOfString:@")" options:0 range:NSMakeRange(open.location + 1, identifier.length - open.location - 1)];
    if (close.location == NSNotFound) {
        return false;
    }
    NSString* token = [identifier substringWithRange:NSMakeRange(open.location + 1, close.location - open.location - 1)];
    ffStrbufSetS(result, token.UTF8String);
    return result->length > 0;
}

// Drop separators and fold to upper case, so `5c-52-1e-88-7e-70` and `5C:52:1E:88:7E:70` match.
static void stripIdentitySeparators(FFstrbuf* strbuf) {
    uint32_t out = 0;
    for (uint32_t i = 0; i < strbuf->length; ++i) {
        char c = strbuf->chars[i];
        if (c >= '0' && c <= '9') {
            strbuf->chars[out++] = c;
        } else if (c >= 'a' && c <= 'f') {
            strbuf->chars[out++] = (char) (c - 'a' + 'A');
        } else if (c >= 'A' && c <= 'F') {
            strbuf->chars[out++] = c;
        }
    }
    strbuf->chars[out] = '\0';
    strbuf->length = out;
}

static IOHIDDeviceRef findHIDDeviceForController(GCController* controller, NSSet* set) {
    if (set == nil || ![controller respondsToSelector:@selector(identifier)]) {
        return nullptr;
    }

    FF_STRBUF_AUTO_DESTROY identity = ffStrbufCreate();
    if (!extractIdentityToken(controller.identifier, &identity)) {
        return nullptr;
    }
    stripIdentitySeparators(&identity);

    for (id value in set) {
        IOHIDDeviceRef device = (__bridge IOHIDDeviceRef) value;
        FF_STRBUF_AUTO_DESTROY serial = ffStrbufCreate();
        ffCfStrGetString(IOHIDDeviceGetProperty(device, CFSTR(kIOHIDSerialNumberKey)), &serial);
        stripIdentitySeparators(&serial);
        if (serial.length > 0 && ffStrbufEqual(&serial, &identity)) {
            return device;
        }
    }
    return nullptr;
}

static uint32_t addGameControllerDevices(FFlist* devices, NSSet* hidSet, NSMutableSet<NSString*>* claimedSerials) {
    NSDate* deadline = [NSDate dateWithTimeIntervalSinceNow:GAMEPAD_GAMECONTROLLER_TIMEOUT_SECONDS];
    while (GCController.controllers.count == 0 && deadline.timeIntervalSinceNow > 0) {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, deadline.timeIntervalSinceNow, true);
    }

    uint32_t count = 0;
    @autoreleasepool {
        for (GCController* controller in GCController.controllers) {
            FFGamepadDevice* device = FF_LIST_ADD(FFGamepadDevice, *devices);
            ffStrbufInit(&device->serial);
            ffStrbufInit(&device->name);
            device->battery = 0;

            IOHIDDeviceRef hidDevice = findHIDDeviceForController(controller, hidSet);
            if (hidDevice) {
                ffCfStrGetString(IOHIDDeviceGetProperty(hidDevice, CFSTR(kIOHIDSerialNumberKey)), &device->serial);
                if (device->serial.length > 0) {
                    FF_STRBUF_AUTO_DESTROY normalized = ffStrbufCreateCopy(&device->serial);
                    stripIdentitySeparators(&normalized);
                    [claimedSerials addObject:[NSString stringWithUTF8String:normalized.chars]];
                }
            }

            if (controller.productCategory) {
                ffStrbufSetS(&device->name, controller.productCategory.UTF8String);
            } else if (controller.vendorName) {
                ffStrbufSetS(&device->name, controller.vendorName.UTF8String);
            } else {
                ffStrbufSetS(&device->name, "MFi Gamepad");
            }

            if (@available(iOS 14.0, *)) {
                GCDeviceBattery* battery = controller.battery;
                if (battery) {
                    int percent = (int) lroundf(battery.batteryLevel * 100.f);
                    device->battery = (uint8_t) (percent < 0 ? 0 : (percent > 100 ? 100 : percent));
                }
            }

            ++count;
        }
    }
    return count;
}

static void enumHIDDevice(IOHIDDeviceRef value, FFlist* devices) {
    FFGamepadDevice* device = FF_LIST_ADD(FFGamepadDevice, *devices);
    ffStrbufInit(&device->serial);
    ffStrbufInit(&device->name);
    device->battery = 0;

    CFStringRef manufacturer = IOHIDDeviceGetProperty(value, CFSTR(kIOHIDManufacturerKey));
    ffCfStrGetString(manufacturer, &device->name);

    CFStringRef product = IOHIDDeviceGetProperty(value, CFSTR(kIOHIDProductKey));
    if (device->name.length) {
        ffCfStrGetString(product, &device->serial);
        ffStrbufAppendC(&device->name, ' ');
        ffStrbufAppend(&device->name, &device->serial);
    } else {
        ffCfStrGetString(product, &device->name);
    }

    CFStringRef serialNumber = IOHIDDeviceGetProperty(value, CFSTR(kIOHIDSerialNumberKey));
    ffCfStrGetString(serialNumber, &device->serial);
}

const char* ffDetectGamepad(FFlist* devices /* List of FFGamepadDevice */) {
    FF_CFTYPE_AUTO_RELEASE IOHIDManagerRef manager = IOHIDManagerCreate(kCFAllocatorDefault, kIOHIDOptionsTypeNone);
    if (!manager) {
        return "IOHIDManagerCreate() failed";
    }
    if (IOHIDManagerOpen(manager, kIOHIDOptionsTypeNone) != kIOReturnSuccess) {
        return "IOHIDManagerOpen() failed";
    }

    NSArray* matchings = @[
        @{ @(kIOHIDDeviceUsagePageKey): @(kHIDPage_GenericDesktop), @(kIOHIDDeviceUsageKey): @(kHIDUsage_GD_Joystick) },
        @{ @(kIOHIDDeviceUsagePageKey): @(kHIDPage_GenericDesktop), @(kIOHIDDeviceUsageKey): @(kHIDUsage_GD_GamePad) },
    ];
    IOHIDManagerSetDeviceMatchingMultiple(manager, (__bridge CFArrayRef) matchings);
    NSSet* set = CFBridgingRelease(IOHIDManagerCopyDevices(manager));

    NSMutableSet<NSString*>* claimedSerials = [NSMutableSet set];
    if (set.count > 0) {
        addGameControllerDevices(devices, set, claimedSerials);
    }

    for (id value in set) {
        IOHIDDeviceRef device = (__bridge IOHIDDeviceRef) value;
        FF_STRBUF_AUTO_DESTROY serial = ffStrbufCreate();
        ffCfStrGetString(IOHIDDeviceGetProperty(device, CFSTR(kIOHIDSerialNumberKey)), &serial);
        if (serial.length > 0 && claimedSerials.count > 0) {
            FF_STRBUF_AUTO_DESTROY normalized = ffStrbufCreateCopy(&serial);
            stripIdentitySeparators(&normalized);
            if ([claimedSerials containsObject:[NSString stringWithUTF8String:normalized.chars]]) {
                continue;
            }
        }
        enumHIDDevice(device, devices);
    }
    IOHIDManagerClose(manager, kIOHIDOptionsTypeNone);

    return nullptr;
}
