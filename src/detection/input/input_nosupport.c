#include "detection/input/input.h"

const char* ffInputEnumerateDevices([[maybe_unused]] FFlist* devices, FFInputDeviceType type) {
    return "Not supported on this platform";
}
