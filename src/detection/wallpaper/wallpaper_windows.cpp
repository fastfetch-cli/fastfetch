extern "C" {
#include "wallpaper.h"
#include "common/debug.h"
#include "common/windows/com.h"
#include "common/windows/unicode.h"
#include "detection/displayserver/displayserver.h"
}

#include <windows.h>
#include <objbase.h>
#include <shobjidl.h>

struct FFWallpaperMonitorContext {
    FFlist* results;
    IDesktopWallpaper* desktopWallpaper;
    const FFDisplayServerResult* displayServer;
};

static BOOL CALLBACK detectMonitorWallpaper(HMONITOR hMonitor, HDC /*hdc*/, LPRECT /*rect*/, LPARAM lParam) {
    MONITORINFOEXW monitorInfo = {};
    monitorInfo.cbSize = sizeof(monitorInfo);
    if (!GetMonitorInfoW(hMonitor, reinterpret_cast<MONITORINFO*>(&monitorInfo))) {
        FF_DEBUG("GetMonitorInfoW() failed");
        return TRUE;
    }

    DISPLAY_DEVICEW device = {};
    device.cb = sizeof(device);
    if (!EnumDisplayDevicesW(monitorInfo.szDevice, 0, &device, EDD_GET_DEVICE_INTERFACE_NAME)) {
        FF_DEBUG("EnumDisplayDevicesW(%ls) failed", monitorInfo.szDevice);
        return TRUE;
    }

    FFWallpaperMonitorContext* context = reinterpret_cast<FFWallpaperMonitorContext*>(lParam);
    LPWSTR wallpaper = nullptr;
    HRESULT hr = context->desktopWallpaper->GetWallpaper(device.DeviceID, &wallpaper);
    if (FAILED(hr) || !wallpaper) {
        FF_DEBUG("IDesktopWallpaper::GetWallpaper(%ls) failed: 0x%08lX (%s)", device.DeviceID, static_cast<unsigned long>(hr), ffDebugHResult(hr));
        return TRUE;
    }

    if (wallpaper[0] != L'\0') {
        const FFstrbuf* displayName = nullptr;
        if (context->displayServer) {
            FF_LIST_FOR_EACH (FFDisplayResult, display, context->displayServer->displays) {
                if (display->id == static_cast<uint64_t>(reinterpret_cast<uintptr_t>(hMonitor))) {
                    displayName = &display->name;
                    break;
                }
            }
        }

        FFWallpaperResult* entry = FF_LIST_ADD(FFWallpaperResult, *context->results);
        if (displayName) {
            ffStrbufInitCopy(&entry->monitorName, displayName);
        } else {
            FF_DEBUG("No display matched HMONITOR %p, falling back to GDI name", static_cast<void*>(hMonitor));
            ffStrbufInitWS(&entry->monitorName, monitorInfo.szDevice);
        }
        ffStrbufInitWS(&entry->path, wallpaper);
        ffStrbufInit(&entry->name);
    }

    CoTaskMemFree(wallpaper);
    return TRUE;
}

const char* ffDetectWallpaper(FFlist* results) {
    const char* comError = ffInitCom();
    if (comError) {
        return comError;
    }

    FF_AUTO_RELEASE_COM_OBJECT IDesktopWallpaper* desktopWallpaper = nullptr;
    HRESULT hr = CoCreateInstance(CLSID_DesktopWallpaper, nullptr, CLSCTX_ALL, IID_IDesktopWallpaper, reinterpret_cast<void**>(&desktopWallpaper));
    if (FAILED(hr) || !desktopWallpaper) {
        FF_DEBUG("CoCreateInstance(DesktopWallpaper) failed: 0x%08lX (%s)", static_cast<unsigned long>(hr), ffDebugHResult(hr));
        return "CoCreateInstance(DesktopWallpaper) failed";
    }

    FFWallpaperMonitorContext context;
    context.results = results;
    context.desktopWallpaper = desktopWallpaper;
    context.displayServer = ffConnectDisplayServer();
    EnumDisplayMonitors(nullptr, nullptr, detectMonitorWallpaper, reinterpret_cast<LPARAM>(&context));

    return nullptr;
}
