#pragma once

// The iOS SDK ships no IOKit/hid/IOHIDLib.h, although IOKit.framework exports the IOHIDManager
// API there. This header provides the subset fastfetch needs. Include it only when
// `__has_include(<IOKit/hid/IOHIDLib.h>)` is false.

#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOKitLib.h>

typedef struct __IOHIDManager* IOHIDManagerRef;
typedef struct __IOHIDDevice* IOHIDDeviceRef;

#define kIOHIDOptionsTypeNone 0
#define kIOHIDOptionsTypeSeizeDevice (1 << 0)

#define kIOHIDDeviceUsagePageKey "DeviceUsagePage"
#define kIOHIDDeviceUsageKey "DeviceUsage"
#define kIOHIDProductKey "Product"
#define kIOHIDManufacturerKey "Manufacturer"
#define kIOHIDSerialNumberKey "SerialNumber"

#define kHIDPage_GenericDesktop 0x01
#define kHIDUsage_GD_Mouse 0x02
#define kHIDUsage_GD_Joystick 0x04
#define kHIDUsage_GD_GamePad 0x05
#define kHIDUsage_GD_Keyboard 0x06

IOHIDManagerRef IOHIDManagerCreate(CFAllocatorRef allocator, uint32_t options);
IOReturn IOHIDManagerOpen(IOHIDManagerRef manager, uint32_t options);
IOReturn IOHIDManagerClose(IOHIDManagerRef manager, uint32_t options);
void IOHIDManagerSetDeviceMatching(IOHIDManagerRef manager, CFDictionaryRef matching);
void IOHIDManagerSetDeviceMatchingMultiple(IOHIDManagerRef manager, CFArrayRef matching);
CFSetRef IOHIDManagerCopyDevices(IOHIDManagerRef manager);
CFTypeRef IOHIDDeviceGetProperty(IOHIDDeviceRef device, CFStringRef key);
