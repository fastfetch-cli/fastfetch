#include "mouse.h"
#include "detection/input/input_ohos.h"

static void addMouse(const char* name, const char* address, void* userData)
{
    FFMouseDevice* device = FF_LIST_ADD(FFMouseDevice, *(FFlist*) userData);
    ffStrbufInitS(&device->name, name);
    ffStrbufInitS(&device->serial, address);
}

const char* ffDetectMouse(FFlist* devices /* List of FFMouseDevice */)
{
    // Pointer devices recognized by OpenHarmony multimodal input, matching IsPointerDevice()
    const int32_t pointerTags =
        FF_OHOS_INPUT_TAG_MOUSE |
        FF_OHOS_INPUT_TAG_TOUCHPAD |
        FF_OHOS_INPUT_TAG_TABLET_PAD |
        FF_OHOS_INPUT_TAG_POINTINGSTICK |
        FF_OHOS_INPUT_TAG_TRACKBALL;

    return ffOHOSInputEnumerateDevices(pointerTags, addMouse, devices);
}
