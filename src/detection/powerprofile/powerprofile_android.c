#include "powerprofile.h"

#include "common/android/binder.h"
#include "common/android/dex.h"
#include "common/debug.h"

// Android has no desktop platform-profile stack: a phone has no ACPI platform_profile, and the
// cpufreq energy_performance_preference file is not there either, so the Linux backend cannot be
// reused. The power mode the OS itself gives the user is Battery Saver, exposed by
// PowerManager.isPowerSaveMode(). That is a Java API with no NDK wrapper, and `dumpsys power`
// needs android.permission.DUMP while `settings` needs INTERACT_ACROSS_USERS -- neither is held by
// an app UID, which is the UID this module is mostly run from.
//
// The service behind PowerManager answers without a permission: IPowerManager.isPowerSaveMode()
// clears the calling identity and reads the battery saver controller state, so an ordinary app can
// call it over /dev/binder. The transaction code is positional and has moved across releases and
// vendor forks, so it is resolved out of the device's own framework.jar rather than assumed; see
// common/android/dex.h.

#define FF_POWERPROFILE_ANDROID_SERVICE "power"
#define FF_POWERPROFILE_ANDROID_DESCRIPTOR "android.os.IPowerManager"
#define FF_POWERPROFILE_ANDROID_JAR "/system/framework/framework.jar"
#define FF_POWERPROFILE_ANDROID_STUB "Landroid/os/IPowerManager$Stub;"
#define FF_POWERPROFILE_ANDROID_IS_POWER_SAVE_MODE "TRANSACTION_isPowerSaveMode"

// The request is only the interface header plus the padded string16 descriptor (68 bytes for this
// one), and the reply is [int32 exception][boolean result]. The reply buffer is oversized so an
// exception message still fits instead of being reported as a buffer error.
#define FF_POWERPROFILE_ANDROID_PARCEL_SIZE 96
#define FF_POWERPROFILE_ANDROID_REPLY_SIZE 256

const char* ffDetectPowerProfile(FFPowerProfileResult* result) {
    int32_t transaction = FF_DEX_STATIC_INT_UNRESOLVED;
    const FFDexStaticIntRequest request = {
        FF_POWERPROFILE_ANDROID_STUB,
        FF_POWERPROFILE_ANDROID_IS_POWER_SAVE_MODE,
        &transaction,
    };
    const char* error = ffDexStaticInts(FF_POWERPROFILE_ANDROID_JAR, &request, 1);
    if (error != nullptr) {
        FF_DEBUG("Reading the transaction code from \"%s\" failed: %s", FF_POWERPROFILE_ANDROID_JAR, error);
        return error;
    }
    if (transaction == FF_DEX_STATIC_INT_UNRESOLVED) {
        FF_DEBUG("IPowerManager$Stub does not declare isPowerSaveMode");
        return "The power service interface does not declare isPowerSaveMode";
    }

    [[gnu::cleanup(ffBinderClose)]] FFBinder binder = { .fd = -1 };
    error = ffBinderOpen(&binder);
    if (error != nullptr) {
        return error;
    }

    [[gnu::cleanup(ffBinderServiceHandleRelease)]] FFBinderServiceHandle service = { .binder = &binder };
    error = ffBinderLookupService(&binder, FF_POWERPROFILE_ANDROID_SERVICE, FF_BINDER_SM_GET_SERVICE, &service.handle);
    if (error != nullptr) {
        return error;
    }
    FF_DEBUG("The \"%s\" service is handle %u, isPowerSaveMode is transaction %d",
        FF_POWERPROFILE_ANDROID_SERVICE, service.handle, transaction);

    uint8_t parcelBuffer[FF_POWERPROFILE_ANDROID_PARCEL_SIZE];
    FFBinderParcel parcel = ffBinderParcelCreate(parcelBuffer, sizeof(parcelBuffer));
    ffBinderParcelPutInterfaceToken(&parcel, FF_POWERPROFILE_ANDROID_DESCRIPTOR);

    uint8_t replyBuffer[FF_POWERPROFILE_ANDROID_REPLY_SIZE];
    FFBinderReply reply = ffBinderReplyCreate(replyBuffer, sizeof(replyBuffer));
    error = ffBinderTransact(&binder, service.handle, (uint32_t) transaction, 0, &parcel, &reply);
    if (error != nullptr) {
        return error;
    }
    if (ffBinderReplyIsStatus(&reply)) {
        FF_DEBUG("isPowerSaveMode answered status %d instead of a parcel", (int) ffBinderReadI32(reply.data, reply.size, 0));
        return "The power service rejected the request";
    }
    const int32_t exception = ffBinderReadI32(reply.data, reply.size, 0);
    if (exception != 0) {
        FF_DEBUG("isPowerSaveMode raised exception %d", exception);
        return "The power service raised an exception";
    }
    if (reply.size < 2 * sizeof(int32_t)) {
        FF_DEBUG("isPowerSaveMode answered a truncated reply of %zu bytes", reply.size);
        return "The power service answered a truncated reply";
    }

    const bool enabled = ffBinderReadI32(reply.data, reply.size, 4) != 0;
    // "Battery Saver" is the name Android Settings gives the mode. When it is off Android has no
    // user-visible profile of its own, so the line says Normal rather than naming a tuned governor.
    ffStrbufSetStatic(&result->profile, enabled ? "Battery Saver" : "Normal");
    result->platformApi = "IPowerManager.isPowerSaveMode";
    FF_DEBUG("Battery saver is %s", enabled ? "enabled" : "disabled");
    return nullptr;
}
