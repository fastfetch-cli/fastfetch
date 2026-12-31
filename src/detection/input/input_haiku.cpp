extern "C" {
#include "detection/input/input.h"
#include "common/debug.h"
}

#include <interface/Input.h>
#include <support/List.h>

extern "C" const char* ffInputEnumerateDevices(FFlist* devices, FFInputDeviceType type) {
    uint32 deviceType;
    switch (type) {
        case FF_INPUT_DEVICE_MOUSE:
            deviceType = B_POINTING_DEVICE;
            break;
        case FF_INPUT_DEVICE_KEYBOARD:
            deviceType = B_KEYBOARD_DEVICE;
            break;
        default:
            return "Invalid input device type";
    }

    BList list;

    status_t status = get_input_devices(&list);
    if (status != B_OK) {
        if (type == FF_INPUT_DEVICE_MOUSE) {
            FF_DEBUG("get_input_devices() failed: status_t 0x%08x", (uint32_t) status);
        } else {
            FF_DEBUG("get_input_devices() failed: %d", (int) status);
        }
        return "get_input_devices() failed";
    }

    for (int32 i = 0, n = list.CountItems(); i < n; i++) {
        BInputDevice* device = (BInputDevice*) list.ItemAt(i);
        if (device->Type() != deviceType || !device->IsRunning()) {
            continue;
        }

        FFInputDevice* item = FF_LIST_ADD(FFInputDevice, *devices);
        ffStrbufInit(&item->serial);
        ffStrbufInitS(&item->name, device->Name());
    }

    return nullptr;
}
