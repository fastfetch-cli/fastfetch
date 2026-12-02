#include "packages.h"
#include "common/io.h"

#include <string.h>

static uint32_t countDpkgPackages(const char* statusPath) {
    FF_STRBUF_AUTO_DESTROY cacheDir = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY cacheContent = ffStrbufCreate();

    uint32_t count;
    if (ffPackagesReadCache(&cacheDir, &cacheContent, statusPath, "dpkg", &count)) {
        return count;
    }

    FF_STRBUF_AUTO_DESTROY content = ffStrbufCreate();
    if (!ffReadFileBuffer(statusPath, &content)) {
        return 0;
    }

    count = 0;
    const char* needle = "Status: install ok installed";
    size_t needleLength = strlen(needle);
    for (char* iter = content.chars; (iter = memmem(iter, content.length - (size_t) (iter - content.chars), needle, needleLength)) != nullptr; iter += needleLength) {
        ++count;
    }

    ffPackagesWriteCache(&cacheDir, &cacheContent, count);

    return count;
}

void ffDetectPackagesImpl(FFPackagesResult* result, FFPackagesOptions* options) {
    // Jailbreaks install everything with dpkg. A rootful jailbreak keeps its database in
    // /Library/dpkg; a rootless one keeps it under /var/jb, which a build for that layout has
    // as TARGET_DIR_ROOT but a build for the rootful one does not.
    if (FF_PACKAGES_IS_ENABLED(options, DPKG)) {
        result->dpkg = countDpkgPackages(FASTFETCH_TARGET_DIR_ROOT "/Library/dpkg/status");
        if (result->dpkg == 0) {
            result->dpkg = countDpkgPackages("/var/jb/Library/dpkg/status");
        }
    }
}
