#include "gamepad.h"
#include "common/debug.h"

#include <GameControllerKit/game_device.h>
#include <GameControllerKit/game_device_event.h>

// Weak references keep fastfetch startable on OHOS versions older than API 21.
// Every call site checks the function pointer before calling it.
__attribute__((weak)) GameController_ErrorCode OH_GameDevice_GetAllDeviceInfos(GameDevice_AllDeviceInfos** allDeviceInfos);
__attribute__((weak)) GameController_ErrorCode OH_GameDevice_DestroyAllDeviceInfos(GameDevice_AllDeviceInfos** allDeviceInfos);
__attribute__((weak)) GameController_ErrorCode OH_GameDevice_AllDeviceInfos_GetCount(
    const GameDevice_AllDeviceInfos* allDeviceInfos, int32_t* count);
__attribute__((weak)) GameController_ErrorCode OH_GameDevice_AllDeviceInfos_GetDeviceInfo(
    const GameDevice_AllDeviceInfos* allDeviceInfos, int32_t index, GameDevice_DeviceInfo** deviceInfo);
__attribute__((weak)) GameController_ErrorCode OH_GameDevice_DestroyDeviceInfo(GameDevice_DeviceInfo** deviceInfo);
__attribute__((weak)) GameController_ErrorCode OH_GameDevice_DeviceInfo_GetName(
    const GameDevice_DeviceInfo* deviceInfo, char** name);
__attribute__((weak)) GameController_ErrorCode OH_GameDevice_DeviceInfo_GetPhysicalAddress(
    const GameDevice_DeviceInfo* deviceInfo, char** physicalAddress);
__attribute__((weak)) GameController_ErrorCode OH_GameDevice_DeviceInfo_GetDeviceType(
    const GameDevice_DeviceInfo* deviceInfo, GameDevice_DeviceType* deviceType);

const char* ffDetectGamepad(FFlist* devices /* List of FFGamepadDevice */)
{
    if (!OH_GameDevice_GetAllDeviceInfos || !OH_GameDevice_DestroyAllDeviceInfos ||
        !OH_GameDevice_AllDeviceInfos_GetCount || !OH_GameDevice_AllDeviceInfos_GetDeviceInfo ||
        !OH_GameDevice_DestroyDeviceInfo || !OH_GameDevice_DeviceInfo_GetName ||
        !OH_GameDevice_DeviceInfo_GetPhysicalAddress || !OH_GameDevice_DeviceInfo_GetDeviceType)
        return "OH_GameDevice_* NDK symbols are unavailable";

    GameDevice_AllDeviceInfos* all = nullptr;
    GameController_ErrorCode res = OH_GameDevice_GetAllDeviceInfos(&all);
    if (res != GAME_CONTROLLER_SUCCESS || !all)
    {
        FF_DEBUG("OH_GameDevice_GetAllDeviceInfos() failed: %d", (int) res);
        return "OH_GameDevice_GetAllDeviceInfos() failed";
    }

    int32_t count = 0;
    if (OH_GameDevice_AllDeviceInfos_GetCount(all, &count) == GAME_CONTROLLER_SUCCESS)
    {
        for (int32_t i = 0; i < count; ++i)
        {
            GameDevice_DeviceInfo* info = nullptr;
            if (OH_GameDevice_AllDeviceInfos_GetDeviceInfo(all, i, &info) != GAME_CONTROLLER_SUCCESS || !info)
                continue;

            GameDevice_DeviceType type = UNKNOWN;
            if (OH_GameDevice_DeviceInfo_GetDeviceType(info, &type) == GAME_CONTROLLER_SUCCESS && type == GAME_PAD)
            {
                char* name = nullptr;
                if (OH_GameDevice_DeviceInfo_GetName(info, &name) == GAME_CONTROLLER_SUCCESS && name && *name)
                {
                    FFGamepadDevice* device = FF_LIST_ADD(FFGamepadDevice, *devices);
                    ffStrbufInit(&device->serial);
                    ffStrbufInitS(&device->name, name);
                    device->battery = 0;

                    char* address = nullptr;
                    if (OH_GameDevice_DeviceInfo_GetPhysicalAddress(info, &address) == GAME_CONTROLLER_SUCCESS && address)
                        ffStrbufSetS(&device->serial, address);
                    free(address);
                }
                free(name);
            }

            OH_GameDevice_DestroyDeviceInfo(&info);
        }
    }

    OH_GameDevice_DestroyAllDeviceInfos(&all);
    return nullptr;
}
