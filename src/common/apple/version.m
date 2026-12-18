#include "common/apple/version.h"
#include "common/strutil.h"

#include <TargetConditionals.h>
#import <Foundation/Foundation.h>

#define APP_CONTENTS_MACOS ".app/Contents/MacOS"

bool ffGetAppNameAndVersion(const char* exePath, FFstrbuf* retName, FFstrbuf* retVersion) {
    char* lastSlash = strrchr(exePath, '/');
    if (!lastSlash) {
        return false;
    }

    char infoPlistPath[PATH_MAX];
    if ((size_t) (lastSlash - exePath) > strlen("X" APP_CONTENTS_MACOS) && memcmp(lastSlash - strlen(APP_CONTENTS_MACOS), APP_CONTENTS_MACOS, strlen(APP_CONTENTS_MACOS)) == 0) {
        // macOS: X.app/Contents/MacOS/Exe -> X.app/Contents/Info.plist
        lastSlash -= strlen("MacOS");
        memcpy(infoPlistPath, exePath, (size_t) (lastSlash - exePath));
        memcpy(infoPlistPath + (lastSlash - exePath), "Info.plist", sizeof("Info.plist"));
    }
    #if TARGET_OS_IPHONE
    else if ((size_t) (lastSlash - exePath) > strlen("X.app") && memcmp(lastSlash - strlen(".app"), ".app", strlen(".app")) == 0) {
        // iOS: X.app/Exe -> X.app/Info.plist (no Contents/MacOS directory)
        memcpy(infoPlistPath, exePath, (size_t) (lastSlash - exePath));
        memcpy(infoPlistPath + (lastSlash - exePath), "/Info.plist", sizeof("/Info.plist"));
    }
    #endif
    else {
        return false;
    }

    NSError* error;
    NSDictionary* dict = [NSDictionary dictionaryWithContentsOfURL:[NSURL fileURLWithPath:@(infoPlistPath)]
                                                             error:&error];
    if (!dict) {
        return false;
    }

    if (retName) {
        NSString* bundleName = dict[@"CFBundleDisplayName"] ?: dict[@"CFBundleName"];
        if (bundleName) {
            ffStrbufSetS(retName, bundleName.UTF8String);
        }
    }

    if (retVersion) {
        NSString* bundleVersion = dict[@"CFBundleShortVersionString"];
        if (bundleVersion) {
            ffStrbufSetS(retVersion, bundleVersion.UTF8String);
        }
    }

    return true;
}
