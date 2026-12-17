#include "packages.h"
#include "common/io.h"
#include "common/strutil.h"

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
    char* line = nullptr;
    size_t len = 0;
    while (ffStrbufGetline(&line, &len, &content)) {
        // Status: <desired action> <error flag> <current status>
        // Count packages whose current status is `installed`, including `hold ok installed`.
        if (ffStrStartsWith(line, "Status: ") && ffStrEndsWith(line, " installed")) {
            ++count;
        }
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
