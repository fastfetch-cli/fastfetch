#include "displayserver.h"
#include "common/apple/mobilegestalt.h"
#include "common/debug.h"

#include <TargetConditionals.h>

// CoreGraphics has no display API on iOS and tvOS, and UIScreen needs UIKit, whose load alone takes
// 8 ms on an A8 and 5 ms on an A10X -- a quarter to a third of a whole default run there.
// MobileGestalt answers the main screen's native size, its backing scale and (on iPhone and iPad)
// its pixel density without it, though not the refresh rate. On an Apple TV the screen is the TV
// and the size is the output mode.
void ffConnectDisplayServerImpl(FFDisplayServerResult* ds) {
#if TARGET_OS_IPHONE && !TARGET_OS_TV
    // iOS has no WindowServer; SpringBoard owns the home screen and application windows.
    ffStrbufSetStatic(&ds->wmProcessName, "SpringBoard");
    ffStrbufSetStatic(&ds->wmPrettyName, "SpringBoard");
#endif

    int64_t width, height;
    const char* error = ffMGGetInt64(CFSTR("main-screen-width"), &width);
    if (!error) {
        error = ffMGGetInt64(CFSTR("main-screen-height"), &height);
    }
    if (error) {
        FF_DEBUG("MGCopyAnswer(main-screen-width / main-screen-height) failed: %s", error);
        return;
    }

    double scale = 1;
    ffMGGetDouble(CFSTR("main-screen-scale"), &scale);

    uint32_t physicalWidth = 0, physicalHeight = 0;
    double pitch; // pixels per inch
    if (ffMGGetDouble(CFSTR("main-screen-pitch"), &pitch) == nullptr && pitch > 0) {
        physicalWidth = (uint32_t) ((double) width / pitch * 25.4 + 0.5);
        physicalHeight = (uint32_t) ((double) height / pitch * 25.4 + 0.5);
    }

    ffdsAppendDisplay(ds,
        (uint32_t) width,
        (uint32_t) height,
        0,
        (uint32_t) (scale * 96 + 0.5),
        0,
        0,
        0,
        0,
        nullptr,
        TARGET_OS_TV ? FF_DISPLAY_TYPE_EXTERNAL : FF_DISPLAY_TYPE_BUILTIN,
        true,
        0,
        physicalWidth,
        physicalHeight,
        "MobileGestalt");
}
