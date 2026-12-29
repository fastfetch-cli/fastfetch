#include "displayserver.h"
#include "common/debug.h"
#include "common/strutil.h"

#include <window_manager/oh_display_manager.h>

// ---------------------------------------------------------------------------------------------
// The NDK route
// ---------------------------------------------------------------------------------------------
//
// HarmonyOS exposes display information through the C API in `libnative_display_manager.so`
// (`OH_NativeDisplayManager_*`). That library is a thin client: it calls into `libdm.z.so`, which
// resolves the DisplayManagerService system ability through SAMgr and transacts with the
// `OHOS.Rosen.IDisplayManager` interface. One call here is therefore one cross-process IPC round
// trip -- 0.03 ms for a default display getter and 0.06 ms for `CreateAllDisplays` on the test
// container -- instead of a fork of `hidumper`, which is the other route to the same data and is
// behind the dump permission.
//
// The NDK library ships with HarmonyOS and is linked directly, unlike the generic Linux path
// where an OHOS-specific library cannot be assumed to exist.
// `CreateAllDisplays` answers every display in one call (API 14); the default display getters
// (API 12) remain as a fallback for older releases.

static void appendDisplay(FFDisplayServerResult* ds, const NativeDisplayManager_DisplayInfo* info, uint64_t defaultId) {
    if (info->width <= 0 || info->height <= 0) {
        return;
    }

    uint32_t width = (uint32_t) info->width;
    uint32_t height = (uint32_t) info->height;

    FFstrbuf name = ffStrbufCreate();
    if (info->name[0] != '\0' && !ffStrEquals(info->name, "UNKNOWN")) {
        ffStrbufSetS(&name, info->name);
    }

    // `physicalWidth` / `physicalHeight` are the panel's native resolution in pixels, not its size
    // in millimetres. The size is derived from the physical dpi, as the Android backend does.
    uint32_t physicalWidth = 0;
    uint32_t physicalHeight = 0;
    if (info->xDPI > 0) {
        physicalWidth = (uint32_t) ((info->physicalWidth > 0 ? (uint32_t) info->physicalWidth : width) * 25.4 / info->xDPI + 0.5);
    }
    if (info->yDPI > 0) {
        physicalHeight = (uint32_t) ((info->physicalHeight > 0 ? (uint32_t) info->physicalHeight : height) * 25.4 / info->yDPI + 0.5);
    }

    // OHOS counts density in dpi with 160 as the 1x baseline, fastfetch uses 96.
    uint32_t dpi = info->densityDPI > 0
        ? (uint32_t) (info->densityDPI * 96 / 160 + 0.5)
        : (uint32_t) (info->densityPixels * 96 + 0.5);

    FFDisplayResult* display = ffdsAppendDisplay(ds,
        width,
        height,
        info->refreshRate,
        dpi,
        0,
        0,
        0,
        (uint32_t) info->rotation,
        &name,
        info->id == 0 ? FF_DISPLAY_TYPE_BUILTIN : FF_DISPLAY_TYPE_UNKNOWN,
        info->id == defaultId,
        info->id,
        physicalWidth,
        physicalHeight,
        "native_display_manager");
    if (display == nullptr) {
        // `ffdsAppendDisplay` moves `name` only when it keeps the display, so it is still ours
        ffStrbufDestroy(&name);
        return;
    }

    if (info->hdrFormat) {
        display->hdrStatus = info->hdrFormat->hdrFormatLength > 0
            ? FF_DISPLAY_HDR_STATUS_SUPPORTED
            : FF_DISPLAY_HDR_STATUS_UNSUPPORTED;
    }
}

static bool detectWithNativeDisplayManager(FFDisplayServerResult* ds) {
    uint64_t defaultId = 0;
    if (OH_NativeDisplayManager_GetDefaultDisplayId(&defaultId) != DISPLAY_MANAGER_OK) {
        defaultId = 0;
    }

    NativeDisplayManager_DisplaysInfo* all = nullptr;
    if (OH_NativeDisplayManager_CreateAllDisplays(&all) == DISPLAY_MANAGER_OK && all) {
        for (uint32_t i = 0; i < all->displaysLength; ++i) {
            appendDisplay(ds, &all->displaysInfo[i], defaultId);
        }
        OH_NativeDisplayManager_DestroyAllDisplays(all);
        if (ds->displays.length > 0) {
            return true;
        }
    }

    // Fallback for releases before API 14, where only the default display getters exist.
    NativeDisplayManager_DisplayInfo info = {};
    info.id = (uint32_t) defaultId;
    info.isAlive = true;
    if (OH_NativeDisplayManager_GetDefaultDisplayWidth(&info.width) != DISPLAY_MANAGER_OK ||
        OH_NativeDisplayManager_GetDefaultDisplayHeight(&info.height) != DISPLAY_MANAGER_OK) {
        FF_DEBUG("OH_NativeDisplayManager_GetDefaultDisplayWidth/Height failed");
        return false;
    }
    info.physicalWidth = info.width;
    info.physicalHeight = info.height;

    OH_NativeDisplayManager_GetDefaultDisplayRefreshRate(&info.refreshRate);
    int32_t densityDpi = 0;
    if (OH_NativeDisplayManager_GetDefaultDisplayDensityDpi(&densityDpi) == DISPLAY_MANAGER_OK) {
        info.densityDPI = (float) densityDpi;
    }
    OH_NativeDisplayManager_GetDefaultDisplayDensityPixels(&info.densityPixels);
    OH_NativeDisplayManager_GetDefaultDisplayDensityXdpi(&info.xDPI);
    OH_NativeDisplayManager_GetDefaultDisplayDensityYdpi(&info.yDPI);
    OH_NativeDisplayManager_GetDefaultDisplayRotation(&info.rotation);

    appendDisplay(ds, &info, defaultId);
    return ds->displays.length > 0;
}

void ffConnectDisplayServerImpl(FFDisplayServerResult* ds) {
    ffStrbufSetStatic(&ds->wmProcessName, "ohos.sceneboard");
    ffStrbufSetStatic(&ds->wmPrettyName, "SceneBoard");
    ffStrbufSetStatic(&ds->wmProtocolName, FF_WM_PROTOCOL_OHOS);
    ffStrbufSetStatic(&ds->dePrettyName, "HarmonyOS");

    if (!detectWithNativeDisplayManager(ds)) {
        FF_DEBUG("Display detection via libnative_display_manager.so failed");
    }
}
