#pragma once

#include "fastfetch.h"

typedef struct FFInputDevice {
    FFstrbuf serial;
    FFstrbuf name;
} FFInputDevice;

static inline void ffInputDevicesDeduplicate(FFlist* devices) {
    FF_LIST_AUTO_DESTROY keys = ffListCreate();
    uint32_t i = 0;
    while (i < devices->length) {
        FFInputDevice* device = FF_LIST_GET(FFInputDevice, *devices, i);
        FFstrbuf key = ffStrbufCreate();
        ffStrbufAppendNS(&key, device->name.length, device->name.chars);
        ffStrbufAppendC(&key, '\0');
        ffStrbufAppendNS(&key, device->serial.length, device->serial.chars);

        if (FF_LIST_CONTAINS(keys, &key, ffStrbufEqual)) {
            ffStrbufDestroy(&key);
            ffStrbufDestroy(&device->serial);
            ffStrbufDestroy(&device->name);
            ffListRemoveAt(devices, (uint32_t) sizeof(FFInputDevice), i);
            continue;
        }

        FFstrbuf* savedKey = FF_LIST_ADD(FFstrbuf, keys);
        ffStrbufInitMove(savedKey, &key);
        ++i;
    }

    FF_LIST_FOR_EACH (FFstrbuf, key, keys) {
        ffStrbufDestroy(key);
    }
}
