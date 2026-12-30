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
    if (!FF_PACKAGES_IS_ENABLED(options, DPKG)) {
        return;
    }

    // The bootstrap prefix is derived by FFPlatform (rootless /var/jb, RootHide randomized jbroot,
    // or rootful /). Probe both Procursus (var/lib/dpkg) and legacy (Library/dpkg) locations.
    FF_STRBUF_AUTO_DESTROY varLibPath = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY libraryPath = ffStrbufCreate();
    if (instance.state.platform.bootstrapRoot.length > 0) {
        ffStrbufSet(&varLibPath, &instance.state.platform.bootstrapRoot);
        ffStrbufSet(&libraryPath, &instance.state.platform.bootstrapRoot);
        ffStrbufAppendS(&varLibPath, "var/lib/dpkg/status");
        ffStrbufAppendS(&libraryPath, "Library/dpkg/status");
    }

    const char* candidates[] = {
        varLibPath.chars,
        libraryPath.chars,
        "/var/jb/var/lib/dpkg/status",
        "/var/jb/Library/dpkg/status",
        "/var/lib/dpkg/status",
        "/Library/dpkg/status",
    };
    for (uint32_t i = 0; i < ARRAY_SIZE(candidates); ++i) {
        if (!*candidates[i]) {
            continue;
        }
        result->dpkg = countDpkgPackages(candidates[i]);
        if (result->dpkg > 0) {
            break;
        }
    }
}
