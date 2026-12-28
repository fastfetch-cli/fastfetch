#include "wm.h"
#include "common/apple/version.h"

const char* ffDetectWMPlugin([[maybe_unused]] FFstrbuf* pluginName) {
    return nullptr;
}

const char* ffDetectWMVersion(const FFstrbuf* wmName, FFstrbuf* result, [[maybe_unused]] FFWMOptions* options) {
    if (!ffStrbufEqualS(wmName, "SpringBoard")) {
        return nullptr;
    }

    // SpringBoard is the iOS home screen and window manager. Its version lives in
    // /System/Library/CoreServices/SpringBoard.app/Info.plist.
    if (ffGetAppNameAndVersion("/System/Library/CoreServices/SpringBoard.app/SpringBoard", nullptr, result)) {
        return nullptr;
    }
    return "Failed to read SpringBoard.app/Info.plist";
}
