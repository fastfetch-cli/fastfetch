#include "theme.h"

#include "detection/os/os.h"

#include <stdlib.h>

const char* ffDetectTheme(FFThemeResult* result) {
    const FFOSResult* os = ffDetectOS();

    char* str_end;
    const char* version = os->version.chars;
    unsigned long osNum = strtoul(version, &str_end, 10);
    if (str_end == version) {
        return nullptr;
    }

    // Apple unified the OS version numbers across all platforms in 26; every platform adopts
    // the Liquid Glass design there (developer.apple.com/documentation/technologyoverviews/liquid-glass).
    if (osNum >= 26) {
        ffStrbufSetStatic(&result->theme1, "Liquid Glass");
    } else if (osNum <= 6) {
        ffStrbufSetStatic(&result->theme1, "Skeuomorphic");
    } else {
        ffStrbufSetStatic(&result->theme1, "Flat");
    }

    return nullptr;
}
