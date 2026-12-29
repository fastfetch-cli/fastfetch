#include "keyboard.h"
#include "detection/input/input_ohos.h"

static void addKeyboard(const char* name, const char* address, void* userData)
{
    FFKeyboardDevice* device = FF_LIST_ADD(FFKeyboardDevice, *(FFlist*) userData);
    ffStrbufInitS(&device->name, name);
    ffStrbufInitS(&device->serial, address);
}

const char* ffDetectKeyboard(FFlist* devices /* List of FFKeyboardDevice */)
{
    return ffOHOSInputEnumerateDevices(FF_OHOS_INPUT_TAG_KEYBOARD, addKeyboard, devices);
}
