#include "camera.h"
#include "common/debug.h"

#include <ohcamera/camera.h>
#include <ohcamera/camera_manager.h>
#include <ohcamera/camera_device.h>

// Weak references keep fastfetch startable on OHOS versions predating API 11.
__attribute__((weak)) Camera_ErrorCode OH_Camera_GetCameraManager(Camera_Manager** cameraManager);
__attribute__((weak)) Camera_ErrorCode OH_Camera_DeleteCameraManager(Camera_Manager* cameraManager);
__attribute__((weak)) Camera_ErrorCode OH_CameraManager_GetSupportedCameras(Camera_Manager* cameraManager, Camera_Device** cameras, uint32_t* size);
__attribute__((weak)) Camera_ErrorCode OH_CameraManager_DeleteSupportedCameras(Camera_Manager* cameraManager, Camera_Device* cameras, uint32_t size);
__attribute__((weak)) Camera_ErrorCode OH_CameraManager_GetSupportedCameraOutputCapability(Camera_Manager* cameraManager, const Camera_Device* camera, Camera_OutputCapability** cameraOutputCapability);
__attribute__((weak)) Camera_ErrorCode OH_CameraManager_DeleteSupportedCameraOutputCapability(Camera_Manager* cameraManager, Camera_OutputCapability* cameraOutputCapability);
__attribute__((weak)) Camera_ErrorCode OH_CameraDevice_GetHostDeviceType(Camera_Device* camera, Camera_HostDeviceType* hostDeviceType);

static void getMaxProfileSize(Camera_Profile** profiles, uint32_t count, uint32_t* width, uint32_t* height) {
    uint64_t maxArea = 0;
    for (uint32_t i = 0; i < count && profiles; ++i) {
        if (!profiles[i]) continue;
        uint64_t area = (uint64_t) profiles[i]->size.width * profiles[i]->size.height;
        if (area > maxArea) {
            maxArea = area;
            *width = profiles[i]->size.width;
            *height = profiles[i]->size.height;
        }
    }
}

const char* ffDetectCamera(FFlist* result) {
    if (!OH_Camera_GetCameraManager || !OH_CameraManager_GetSupportedCameras) {
        return "OH_CameraManager API is unavailable";
    }

    Camera_Manager* manager = nullptr;
    Camera_ErrorCode rc = OH_Camera_GetCameraManager(&manager);
    if (rc != CAMERA_OK || !manager) {
        FF_DEBUG("OH_Camera_GetCameraManager() returned %d", (int) rc);
        return "OH_Camera_GetCameraManager() failed";
    }

    Camera_Device* cameras = nullptr;
    uint32_t size = 0;
    rc = OH_CameraManager_GetSupportedCameras(manager, &cameras, &size);
    if (rc != CAMERA_OK) {
        FF_DEBUG("OH_CameraManager_GetSupportedCameras() returned %d", (int) rc);
        if (OH_Camera_DeleteCameraManager) OH_Camera_DeleteCameraManager(manager);
        return "OH_CameraManager_GetSupportedCameras() failed";
    }

    for (uint32_t i = 0; i < size && cameras; ++i) {
        FFCameraResult* camera = FF_LIST_ADD(FFCameraResult, *result);
        ffStrbufInit(&camera->name);
        ffStrbufInit(&camera->vendor);
        ffStrbufInit(&camera->id);
        ffStrbufInit(&camera->colorspace);
        camera->width = 0;
        camera->height = 0;

        if (cameras[i].cameraId) ffStrbufSetS(&camera->id, cameras[i].cameraId);

        switch (cameras[i].cameraPosition) {
            case CAMERA_POSITION_FRONT: ffStrbufInitStatic(&camera->name, "builtin-front"); break;
            case CAMERA_POSITION_BACK: ffStrbufInitStatic(&camera->name, "builtin-back"); break;
            default: ffStrbufInitStatic(&camera->name, "Unknown"); break;
        }

        Camera_HostDeviceType hostType = HOST_DEVICE_TYPE_UNKNOWN_TYPE;
        if (OH_CameraDevice_GetHostDeviceType && OH_CameraDevice_GetHostDeviceType(&cameras[i], &hostType) == CAMERA_OK) {
            if (hostType != HOST_DEVICE_TYPE_PHONE && hostType != HOST_DEVICE_TYPE_TABLET && hostType != HOST_DEVICE_TYPE_UNKNOWN_TYPE) {
                ffStrbufSetStatic(&camera->name, "builtin-external");
            }
        }

        if (OH_CameraManager_GetSupportedCameraOutputCapability) {
            Camera_OutputCapability* capability = nullptr;
            if (OH_CameraManager_GetSupportedCameraOutputCapability(manager, &cameras[i], &capability) == CAMERA_OK && capability) {
                getMaxProfileSize(capability->photoProfiles, capability->photoProfilesSize, &camera->width, &camera->height);
                if (camera->width == 0) {
                    getMaxProfileSize(capability->previewProfiles, capability->previewProfilesSize, &camera->width, &camera->height);
                }
                if (OH_CameraManager_DeleteSupportedCameraOutputCapability) {
                    OH_CameraManager_DeleteSupportedCameraOutputCapability(manager, capability);
                }
            }
        }

        FF_DEBUG("OHOS camera[%u]: name=%s id=%s %ux%u", i, camera->name.chars, camera->id.chars, camera->width, camera->height);
    }

    if (cameras && OH_CameraManager_DeleteSupportedCameras) {
        OH_CameraManager_DeleteSupportedCameras(manager, cameras, size);
    }
    if (OH_Camera_DeleteCameraManager) OH_Camera_DeleteCameraManager(manager);

    return nullptr;
}
