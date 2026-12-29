#pragma once

#include "fastfetch.h"

// Bits of libinput's evdev_device_udev_tags, returned by OH_Input_GetCapabilities()
// (OHOS InputDevice::GetType() -> libinput_device_get_tags()).
enum FFOHOSInputTag
{
    FF_OHOS_INPUT_TAG_INPUT         = 1 << 0,
    FF_OHOS_INPUT_TAG_KEYBOARD      = 1 << 1,
    FF_OHOS_INPUT_TAG_MOUSE         = 1 << 2,
    FF_OHOS_INPUT_TAG_TOUCHPAD      = 1 << 3,
    FF_OHOS_INPUT_TAG_TOUCHSCREEN   = 1 << 4,
    FF_OHOS_INPUT_TAG_TABLET        = 1 << 5,
    FF_OHOS_INPUT_TAG_JOYSTICK      = 1 << 6,
    FF_OHOS_INPUT_TAG_ACCELEROMETER = 1 << 7,
    FF_OHOS_INPUT_TAG_TABLET_PAD    = 1 << 8,
    FF_OHOS_INPUT_TAG_POINTINGSTICK = 1 << 9,
    FF_OHOS_INPUT_TAG_TRACKBALL     = 1 << 10,
    FF_OHOS_INPUT_TAG_SWITCH        = 1 << 11,
};

typedef void (*FFOHOSInputDeviceCallback)(const char* name, const char* address, void* userData);

const char* ffOHOSInputEnumerateDevices(int32_t requiredTags, FFOHOSInputDeviceCallback callback, void* userData);
