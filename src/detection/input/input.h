#pragma once

#include "fastfetch.h"

typedef enum FFInputDeviceType {
    FF_INPUT_DEVICE_MOUSE,
    FF_INPUT_DEVICE_KEYBOARD,
} FFInputDeviceType;

typedef struct FFInputDevice {
    FFstrbuf serial;
    FFstrbuf name;
} FFInputDevice;

const char* ffInputEnumerateDevices(FFlist* devices, FFInputDeviceType type);
void ffInputDeduplicateDevices(FFlist* devices);
