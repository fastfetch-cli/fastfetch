#include "bootmgr.h"
#include "common/io.h"
#include "common/debug.h"
#include "common/apple/cf_helpers.h"

#include <IOKit/IOKitLib.h>
#include <TargetConditionals.h>

static const char* detectSecureBoot(bool* result) {
#if __aarch64__
    FF_IOOBJECT_AUTO_RELEASE io_registry_entry_t entryDevice = IORegistryEntryFromPath(MACH_PORT_NULL, "IODeviceTree:/chosen");
    if (!entryDevice) {
        FF_DEBUG("IORegistryEntryFromPath(\"IODeviceTree:/chosen\") failed");
        return "IORegistryEntryFromPath() failed";
    }

    FF_CFTYPE_AUTO_RELEASE CFTypeRef prop = IORegistryEntryCreateCFProperty(entryDevice, CFSTR("secure-boot"), kCFAllocatorDefault, kNilOptions);
    if (!prop) {
        FF_DEBUG("IORegistryEntryCreateCFProperty(\"secure-boot\") failed");
        return "IORegistryEntryCreateCFProperty() failed";
    }

    if (CFGetTypeID(prop) != CFDataGetTypeID() || CFDataGetLength((CFDataRef) prop) == 0) {
        FF_DEBUG("Invalid secure-boot property");
        return "Invalid secure-boot property";
    }

    *result = (bool) *CFDataGetBytePtr((CFDataRef) prop);
#else
    FF_IOOBJECT_AUTO_RELEASE io_registry_entry_t entryDevice = IORegistryEntryFromPath(MACH_PORT_NULL, "IODeviceTree:/options");
    if (!entryDevice) {
        FF_DEBUG("IORegistryEntryFromPath(\"IODeviceTree:/options\") failed");
        return "IORegistryEntryFromPath() failed";
    }

    FF_CFTYPE_AUTO_RELEASE CFTypeRef prop = IORegistryEntryCreateCFProperty(entryDevice, CFSTR("94b73556-2197-4702-82a8-3e1337dafbfb:AppleSecureBootPolicy"), kCFAllocatorDefault, 0);
    if (!prop) {
        FF_DEBUG("IORegistryEntryCreateCFProperty(AppleSecureBootPolicy) failed");
        return "IORegistryEntryCreateCFProperty() failed";
    }

    if (CFGetTypeID(prop) != CFDataGetTypeID() || CFDataGetLength((CFDataRef) prop) == 0) {
        FF_DEBUG("Invalid secure-boot property");
        return "Invalid secure-boot property";
    }

    *result = *CFDataGetBytePtr((CFDataRef) prop) != 0x02 /* Permissive Security */;
#endif

    return nullptr;
}

const char* ffDetectBootmgr(FFBootmgrResult* result) {
    if (ffPathExists("/System/Library/CoreServices/boot.efi", FF_PATHTYPE_FILE)) {
        ffStrbufSetStatic(&result->firmware, "/System/Library/CoreServices/boot.efi");
    }

    #ifdef __aarch64__
    FF_IOOBJECT_AUTO_RELEASE io_registry_entry_t deviceChosen = IORegistryEntryFromPath(MACH_PORT_NULL, "IODeviceTree:/chosen");
    if (deviceChosen) {
        FF_CFTYPE_AUTO_RELEASE CFStringRef tag = IORegistryEntryCreateCFProperty(deviceChosen, CFSTR("iboot-stage-two-tag"), kCFAllocatorDefault, kNilOptions)
            ?: IORegistryEntryCreateCFProperty(deviceChosen, CFSTR("system-firmware-version"), kCFAllocatorDefault, kNilOptions);
#if TARGET_OS_IPHONE
        if (!tag) // iOS doesn't publish `iboot-stage-two-tag`
            tag = IORegistryEntryCreateCFProperty(deviceChosen, CFSTR("firmware-version"), kCFAllocatorDefault, kNilOptions);
#endif
        if (tag) {
            ffCfStrGetString(tag, &result->name);
            ffStrbufSubstrBeforeFirstC(&result->name, '-');
        }
    }
    #endif

    if (!result->name.length) {
        ffStrbufSetStatic(&result->name, "iBoot");
    }

    detectSecureBoot(&result->secureBoot);

    return nullptr;
}
