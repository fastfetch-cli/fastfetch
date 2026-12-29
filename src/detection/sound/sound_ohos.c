#include "sound.h"
#include "common/debug.h"

#include <ohaudio/native_audio_manager.h>
#include <ohaudio/native_audio_routing_manager.h>
#include <ohaudio/native_audio_device_base.h>
#include <ohaudio/native_audio_volume_manager.h>

// Weak references keep fastfetch startable on OHOS versions older than the API that introduced
// these entry points. Every call site checks the function pointer before calling it.
__attribute__((weak)) OH_AudioCommon_Result OH_GetAudioManager(OH_AudioManager** audioManager);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioManager_GetAudioRoutingManager(OH_AudioRoutingManager** audioRoutingManager);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioManager_GetAudioVolumeManager(OH_AudioVolumeManager** volumeManager);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioRoutingManager_GetPreferredOutputDevice(OH_AudioRoutingManager* audioRoutingManager,
    OH_AudioStream_Usage streamUsage, OH_AudioDeviceDescriptorArray** audioDeviceDescriptorArray);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioRoutingManager_GetDevices(OH_AudioRoutingManager* audioRoutingManager,
    OH_AudioDevice_Flag deviceFlag, OH_AudioDeviceDescriptorArray** audioDeviceDescriptorArray);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioRoutingManager_ReleaseDevices(OH_AudioRoutingManager* audioRoutingManager,
    OH_AudioDeviceDescriptorArray* audioDeviceDescriptorArray);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioDeviceDescriptor_GetDeviceRole(OH_AudioDeviceDescriptor* audioDeviceDescriptor,
    OH_AudioDevice_Role* deviceRole);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioDeviceDescriptor_GetDeviceType(OH_AudioDeviceDescriptor* audioDeviceDescriptor,
    OH_AudioDevice_Type* deviceType);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioDeviceDescriptor_GetDeviceDisplayName(OH_AudioDeviceDescriptor* audioDeviceDescriptor,
    char** displayName);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioDeviceDescriptor_GetDeviceName(OH_AudioDeviceDescriptor* audioDeviceDescriptor,
    char** name);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioVolumeManager_GetVolumeByUsage(OH_AudioVolumeManager* volumeManager,
    OH_AudioStream_Usage usage, int32_t* volumeLevel);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioVolumeManager_GetMinVolumeByUsage(OH_AudioVolumeManager* volumeManager,
    OH_AudioStream_Usage usage, int32_t* minVolumeLevel);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioVolumeManager_GetMaxVolumeByUsage(OH_AudioVolumeManager* volumeManager,
    OH_AudioStream_Usage usage, int32_t* maxVolumeLevel);
__attribute__((weak)) OH_AudioCommon_Result OH_AudioVolumeManager_IsMuteByUsage(OH_AudioVolumeManager* volumeManager,
    OH_AudioStream_Usage usage, bool* muted);

typedef struct FFSoundOhosDeviceName {
    OH_AudioDevice_Type type;
    const char* identifier;
    const char* name;
} FFSoundOhosDeviceName;

static const FFSoundOhosDeviceName FF_SOUND_OHOS_DEVICE_NAMES[] = {
    { AUDIO_DEVICE_TYPE_EARPIECE, "BUILTIN_EARPIECE", "Built-in Earpiece" },
    { AUDIO_DEVICE_TYPE_SPEAKER, "BUILTIN_SPEAKER", "Built-in Speaker" },
    { AUDIO_DEVICE_TYPE_WIRED_HEADSET, "WIRED_HEADSET", "Wired Headset" },
    { AUDIO_DEVICE_TYPE_WIRED_HEADPHONES, "WIRED_HEADPHONES", "Wired Headphones" },
    { AUDIO_DEVICE_TYPE_BLUETOOTH_SCO, "BLUETOOTH_SCO", "Bluetooth SCO" },
    { AUDIO_DEVICE_TYPE_BLUETOOTH_A2DP, "BLUETOOTH_A2DP", "Bluetooth A2DP" },
    { AUDIO_DEVICE_TYPE_MIC, "BUILTIN_MIC", "Built-in Microphone" },
    { AUDIO_DEVICE_TYPE_USB_HEADSET, "USB_HEADSET", "USB Headset" },
    { AUDIO_DEVICE_TYPE_DISPLAY_PORT, "DISPLAY_PORT", "Display Port" },
    { AUDIO_DEVICE_TYPE_REMOTE_CAST, "REMOTE_CAST", "Remote Cast" },
    { AUDIO_DEVICE_TYPE_USB_DEVICE, "USB_DEVICE", "USB Device" },
    { AUDIO_DEVICE_TYPE_ACCESSORY, "ACCESSORY", "Accessory" },
    { AUDIO_DEVICE_TYPE_HDMI, "HDMI", "HDMI" },
    { AUDIO_DEVICE_TYPE_LINE_DIGITAL, "LINE_DIGITAL", "Line (Digital)" },
    { AUDIO_DEVICE_TYPE_HEARING_AID, "HEARING_AID", "Hearing Aid" },
    { AUDIO_DEVICE_TYPE_NEARLINK, "NEARLINK", "Nearlink" },
    { AUDIO_DEVICE_TYPE_DEFAULT, "DEFAULT", "Default Device" },
};

static const FFSoundOhosDeviceName* soundOhosDeviceName(OH_AudioDevice_Type type) {
    for (size_t i = 0; i < ARRAY_SIZE(FF_SOUND_OHOS_DEVICE_NAMES); ++i) {
        if (FF_SOUND_OHOS_DEVICE_NAMES[i].type == type) {
            return &FF_SOUND_OHOS_DEVICE_NAMES[i];
        }
    }
    return nullptr;
}

static void soundOhosReleaseDevices(OH_AudioRoutingManager* manager, OH_AudioDeviceDescriptorArray** array) {
    if (*array != nullptr && OH_AudioRoutingManager_ReleaseDevices) {
        OH_AudioRoutingManager_ReleaseDevices(manager, *array);
        *array = nullptr;
    }
}

static OH_AudioDeviceDescriptor* soundOhosFirstOutputDevice(OH_AudioRoutingManager* manager, OH_AudioDeviceDescriptorArray** array) {
    *array = nullptr;

    if (OH_AudioRoutingManager_GetPreferredOutputDevice) {
        OH_AudioCommon_Result rc = OH_AudioRoutingManager_GetPreferredOutputDevice(manager, AUDIOSTREAM_USAGE_MUSIC, array);
        if (rc == AUDIOCOMMON_RESULT_SUCCESS && *array != nullptr && (*array)->size > 0 && (*array)->descriptors != nullptr && (*array)->descriptors[0] != nullptr) {
            return (*array)->descriptors[0];
        }
        FF_DEBUG("OH_AudioRoutingManager_GetPreferredOutputDevice() returned %d", (int) rc);
        soundOhosReleaseDevices(manager, array);
    }

    if (OH_AudioRoutingManager_GetDevices) {
        OH_AudioCommon_Result rc = OH_AudioRoutingManager_GetDevices(manager, AUDIO_DEVICE_FLAG_OUTPUT, array);
        if (rc == AUDIOCOMMON_RESULT_SUCCESS && *array != nullptr && (*array)->size > 0 && (*array)->descriptors != nullptr) {
            for (uint32_t i = 0; i < (*array)->size; ++i) {
                OH_AudioDeviceDescriptor* descriptor = (*array)->descriptors[i];
                if (descriptor == nullptr) continue;
                if (OH_AudioDeviceDescriptor_GetDeviceRole) {
                    OH_AudioDevice_Role role = AUDIO_DEVICE_ROLE_OUTPUT;
                    if (OH_AudioDeviceDescriptor_GetDeviceRole(descriptor, &role) != AUDIOCOMMON_RESULT_SUCCESS || role != AUDIO_DEVICE_ROLE_OUTPUT) {
                        continue;
                    }
                }
                return descriptor;
            }
        }
        else {
            FF_DEBUG("OH_AudioRoutingManager_GetDevices() returned %d", (int) rc);
        }
        soundOhosReleaseDevices(manager, array);
    }

    return nullptr;
}

static uint8_t soundOhosVolume(OH_AudioVolumeManager* volumeManager) {
    if (volumeManager == nullptr ||
        OH_AudioVolumeManager_GetVolumeByUsage == nullptr ||
        OH_AudioVolumeManager_GetMinVolumeByUsage == nullptr ||
        OH_AudioVolumeManager_GetMaxVolumeByUsage == nullptr) {
        return FF_SOUND_VOLUME_UNKNOWN;
    }

    int32_t volume = 0, minimum = 0, maximum = 0;
    if (OH_AudioVolumeManager_GetVolumeByUsage(volumeManager, AUDIOSTREAM_USAGE_MUSIC, &volume) != AUDIOCOMMON_RESULT_SUCCESS ||
        OH_AudioVolumeManager_GetMinVolumeByUsage(volumeManager, AUDIOSTREAM_USAGE_MUSIC, &minimum) != AUDIOCOMMON_RESULT_SUCCESS ||
        OH_AudioVolumeManager_GetMaxVolumeByUsage(volumeManager, AUDIOSTREAM_USAGE_MUSIC, &maximum) != AUDIOCOMMON_RESULT_SUCCESS) {
        return FF_SOUND_VOLUME_UNKNOWN;
    }

    if (OH_AudioVolumeManager_IsMuteByUsage) {
        bool muted = false;
        if (OH_AudioVolumeManager_IsMuteByUsage(volumeManager, AUDIOSTREAM_USAGE_MUSIC, &muted) == AUDIOCOMMON_RESULT_SUCCESS && muted) {
            return 0;
        }
    }

    if (maximum <= minimum) return FF_SOUND_VOLUME_UNKNOWN;
    if (volume <= minimum) return 0;
    if (volume >= maximum) return 100;
    return (uint8_t) (((volume - minimum) * 100 + (maximum - minimum) / 2) / (maximum - minimum));
}

const char* ffDetectSound(FFSoundOptions* options, FFlist* devices) {
    // No OHOS NDK call exposes whether a media stream is actively playing; only the main output
    // device can be reported reliably.
    if (options->soundType == FF_SOUND_TYPE_ACTIVE) return nullptr;

    if (OH_GetAudioManager == nullptr ||
        OH_AudioManager_GetAudioRoutingManager == nullptr ||
        OH_AudioDeviceDescriptor_GetDeviceType == nullptr ||
        OH_AudioRoutingManager_ReleaseDevices == nullptr) {
        return "The OHOS audio NDK API is unavailable";
    }

    OH_AudioManager* audioManager = nullptr;
    OH_AudioCommon_Result rc = OH_GetAudioManager(&audioManager);
    if (rc != AUDIOCOMMON_RESULT_SUCCESS || audioManager == nullptr) {
        FF_DEBUG("OH_GetAudioManager() returned %d", (int) rc);
        return "Failed to acquire the OHOS audio manager";
    }

    OH_AudioRoutingManager* routingManager = nullptr;
    rc = OH_AudioManager_GetAudioRoutingManager(&routingManager);
    if (rc != AUDIOCOMMON_RESULT_SUCCESS || routingManager == nullptr) {
        FF_DEBUG("OH_AudioManager_GetAudioRoutingManager() returned %d", (int) rc);
        return "Failed to acquire the OHOS audio routing manager";
    }

    OH_AudioDeviceDescriptorArray* array = nullptr;
    OH_AudioDeviceDescriptor* descriptor = soundOhosFirstOutputDevice(routingManager, &array);
    if (descriptor == nullptr) {
        return "The OHOS audio service selected no output device";
    }

    OH_AudioDevice_Type deviceType = AUDIO_DEVICE_TYPE_INVALID;
    rc = OH_AudioDeviceDescriptor_GetDeviceType(descriptor, &deviceType);
    const FFSoundOhosDeviceName* name = rc == AUDIOCOMMON_RESULT_SUCCESS ? soundOhosDeviceName(deviceType) : nullptr;
    if (rc != AUDIOCOMMON_RESULT_SUCCESS) {
        FF_DEBUG("OH_AudioDeviceDescriptor_GetDeviceType() returned %d", (int) rc);
    }

    FF_STRBUF_AUTO_DESTROY deviceName = ffStrbufCreate();
    char* apiName = nullptr;
    if (OH_AudioDeviceDescriptor_GetDeviceDisplayName &&
        OH_AudioDeviceDescriptor_GetDeviceDisplayName(descriptor, &apiName) == AUDIOCOMMON_RESULT_SUCCESS &&
        apiName != nullptr && *apiName != '\0') {
        ffStrbufSetS(&deviceName, apiName);
    } else {
        apiName = nullptr;
        if (OH_AudioDeviceDescriptor_GetDeviceName &&
            OH_AudioDeviceDescriptor_GetDeviceName(descriptor, &apiName) == AUDIOCOMMON_RESULT_SUCCESS &&
            apiName != nullptr && *apiName != '\0') {
            ffStrbufSetS(&deviceName, apiName);
        }
    }
    if (deviceName.length == 0) {
        ffStrbufSetStatic(&deviceName, name != nullptr ? name->name : "Unknown Device");
    }

    OH_AudioVolumeManager* volumeManager = nullptr;
    uint8_t volume = FF_SOUND_VOLUME_UNKNOWN;
    if (OH_AudioManager_GetAudioVolumeManager &&
        OH_AudioManager_GetAudioVolumeManager(&volumeManager) == AUDIOCOMMON_RESULT_SUCCESS) {
        volume = soundOhosVolume(volumeManager);
    }

    FFSoundDevice* device = FF_LIST_ADD(FFSoundDevice, *devices);
    ffStrbufInitS(&device->identifier, name != nullptr ? name->identifier : "UNKNOWN");
    ffStrbufInitMove(&device->name, &deviceName);
    ffStrbufInitStatic(&device->platformApi, "OH_AudioRoutingManager");
    device->volume = volume;
    device->type = FF_SOUND_TYPE_MAIN;

    FF_DEBUG("OHOS sound: \"%s\" (%s) type %d, volume %u", device->name.chars, device->identifier.chars, (int) deviceType, volume);
    soundOhosReleaseDevices(routingManager, &array);
    return nullptr;
}
