#include "detection/input/input.h"
#include "common/debug.h"

// OHOS NDK oh_input_manager.h uses OH_PixelmapNative without providing its typedef in C mode
typedef struct OH_PixelmapNative OH_PixelmapNative;
#include <multimodalinput/oh_input_manager.h>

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

// Weak references keep fastfetch startable on OHOS versions older than API 13.
// Every call site checks the function pointer before calling it.
__attribute__((weak)) Input_Result OH_Input_GetDeviceIds(int32_t* deviceIds, int32_t inSize, int32_t* outSize);
__attribute__((weak)) Input_DeviceInfo* OH_Input_CreateDeviceInfo(void);
__attribute__((weak)) void OH_Input_DestroyDeviceInfo(Input_DeviceInfo** deviceInfo);
__attribute__((weak)) Input_Result OH_Input_GetDevice(int32_t deviceId, Input_DeviceInfo** deviceInfo);
__attribute__((weak)) Input_Result OH_Input_GetCapabilities(Input_DeviceInfo* deviceInfo, int32_t* capabilities);
__attribute__((weak)) Input_Result OH_Input_GetDeviceName(Input_DeviceInfo* deviceInfo, char** name);
__attribute__((weak)) Input_Result OH_Input_GetDeviceAddress(Input_DeviceInfo* deviceInfo, char** address);

const char* ffInputEnumerateDevices(FFlist* devices, FFInputDeviceType type)
{
    int32_t requiredTags;
    switch (type)
    {
        case FF_INPUT_DEVICE_MOUSE:
            requiredTags =
                FF_OHOS_INPUT_TAG_MOUSE |
                FF_OHOS_INPUT_TAG_TOUCHPAD |
                FF_OHOS_INPUT_TAG_TABLET_PAD |
                FF_OHOS_INPUT_TAG_POINTINGSTICK |
                FF_OHOS_INPUT_TAG_TRACKBALL;
            break;
        case FF_INPUT_DEVICE_KEYBOARD:
            requiredTags = FF_OHOS_INPUT_TAG_KEYBOARD;
            break;
        default:
            return "Invalid input device type";
    }

    if (!OH_Input_GetDeviceIds || !OH_Input_CreateDeviceInfo || !OH_Input_DestroyDeviceInfo ||
        !OH_Input_GetDevice || !OH_Input_GetCapabilities || !OH_Input_GetDeviceName ||
        !OH_Input_GetDeviceAddress)
        return "OH_Input_* NDK symbols are unavailable";

    int32_t ids[128];
    int32_t count = 0;
    if (OH_Input_GetDeviceIds(ids, (int32_t) ARRAY_SIZE(ids), &count) != INPUT_SUCCESS)
    {
        FF_DEBUG("OH_Input_GetDeviceIds() failed");
        return "OH_Input_GetDeviceIds() failed";
    }

    for (int32_t i = 0; i < count; ++i)
    {
        Input_DeviceInfo* info = OH_Input_CreateDeviceInfo();
        if (!info) continue;

        if (OH_Input_GetDevice(ids[i], &info) == INPUT_SUCCESS)
        {
            int32_t capabilities = 0;
            if (OH_Input_GetCapabilities(info, &capabilities) == INPUT_SUCCESS &&
                (capabilities & requiredTags) != 0)
            {
                char* name = nullptr;
                if (OH_Input_GetDeviceName(info, &name) == INPUT_SUCCESS && name && *name)
                {
                    char* address = nullptr;
                    if (OH_Input_GetDeviceAddress(info, &address) != INPUT_SUCCESS || !address) address = nullptr;
                    FFInputDevice* device = FF_LIST_ADD(FFInputDevice, *devices);
                    ffStrbufInitS(&device->name, name);
                    ffStrbufInitS(&device->serial, address ?: "");
                }
            }
        }

        OH_Input_DestroyDeviceInfo(&info);
    }

    return nullptr;
}
