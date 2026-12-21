#include "chassis.h"
#include "common/debug.h"
#include "detection/host/host.h"

#include <TargetConditionals.h>

const char* ffDetectChassis(FFChassisResult* result) {
    FFHostResult host = {
        .family = ffStrbufCreate(),
        .name = ffStrbufCreate(),
        .version = ffStrbufCreate(),
        .sku = ffStrbufCreate(),
        .serial = ffStrbufCreate(),
        .uuid = ffStrbufCreate(),
        .vendor = ffStrbufCreate(),
    };
    const char* hostError = ffDetectHost(&host);
    if (hostError != nullptr) {
        FF_DEBUG("ffDetectHost() failed: %s", hostError);
        return "Failed to detect host";
    }

#if TARGET_OS_IPHONE
    if (ffStrbufStartsWithS(&host.family, "iPad")) {
        ffStrbufSetStatic(&result->type, "Tablet");
    } else if (ffStrbufStartsWithS(&host.family, "iPhone") || ffStrbufStartsWithS(&host.family, "iPod")) {
        ffStrbufSetStatic(&result->type, "Hand Held");
    } else if (ffStrbufStartsWithS(&host.family, "AppleTV")) {
        ffStrbufSetStatic(&result->type, "Set Top Box");
    } else
#endif
    if (ffStrbufStartsWithS(&host.name, "MacBook ")) {
        ffStrbufSetStatic(&result->type, "Laptop");
    } else if (ffStrbufStartsWithS(&host.name, "Mac mini ") ||
        ffStrbufStartsWithS(&host.name, "Mac Studio ")) {
        ffStrbufSetStatic(&result->type, "Mini PC");
    } else if (ffStrbufStartsWithS(&host.name, "iMac ")) {
        ffStrbufSetStatic(&result->type, "All in One");
    } else {
        ffStrbufSetStatic(&result->type, "Desktop");
    }

    ffStrbufSet(&result->vendor, &host.vendor);

    ffStrbufDestroy(&host.family);
    ffStrbufDestroy(&host.name);
    ffStrbufDestroy(&host.version);
    ffStrbufDestroy(&host.sku);
    ffStrbufDestroy(&host.serial);
    ffStrbufDestroy(&host.uuid);
    ffStrbufDestroy(&host.vendor);

    return nullptr;
}
