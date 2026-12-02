#include "packages.h"

#include "common/io.h"
#include "common/settings.h"
#include "common/strutil.h"

static uint32_t getSQLite3Int(const char* dbPath, const char* query, const char* packageId) {
    FF_STRBUF_AUTO_DESTROY cacheDir = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY cacheContent = ffStrbufCreate();

    uint32_t num_elements;
    if (ffPackagesReadCache(&cacheDir, &cacheContent, dbPath, packageId, &num_elements)) {
        return num_elements;
    }

    num_elements = (uint32_t) ffSettingsGetSQLite3Int(dbPath, query);

    ffPackagesWriteCache(&cacheDir, &cacheContent, num_elements);

    return num_elements;
}

// flatpkg keeps its store at /var/db/flatpkg. The layout mirrors Flatpak's
// ostree-style store: <kind>/<id>/<arch>/<branch>/active, where `active` is a
// symlink to the deployed revision. See flatpkg's src/shared/store.c.
static uint32_t getFlatpkgDeployedBranches(FFstrbuf* baseDir) {
    // baseDir: <store>/<kind>/<id>/<arch>/
    const uint32_t baseLength = baseDir->length;
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    if (dirp == nullptr) {
        return 0;
    }

    uint32_t num_elements = 0;
    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (entry->d_type == DT_DIR && entry->d_name[0] != '.') {
            ffStrbufAppendS(baseDir, entry->d_name);
            ffStrbufAppendS(baseDir, "/active");
            if (ffPathExists(baseDir->chars, FF_PATHTYPE_DIRECTORY)) { // stat() follows the symlink
                ++num_elements;
            }
            ffStrbufSubstrBefore(baseDir, baseLength);
        }
    }
    return num_elements;
}

static uint32_t getFlatpkgRuntimePackages(FFstrbuf* baseDir) {
    // baseDir: <store>/runtime/<id>/
    const uint32_t baseLength = baseDir->length;
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    if (dirp == nullptr) {
        return 0;
    }

    uint32_t num_elements = 0;
    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (entry->d_type == DT_DIR && entry->d_name[0] != '.') {
            ffStrbufAppendS(baseDir, entry->d_name);
            ffStrbufAppendC(baseDir, '/');
            num_elements += getFlatpkgDeployedBranches(baseDir);
            ffStrbufSubstrBefore(baseDir, baseLength);
        }
    }
    return num_elements;
}

static bool getFlatpkgAppDeployed(FFstrbuf* baseDir) {
    // baseDir: <store>/app/<id>/
    const uint32_t baseLength = baseDir->length;

    // An app also counts as deployed when it has a pointer file, which is how
    // flatpkg marks apps exported for the host.
    ffStrbufAppendS(baseDir, "pointer");
    const bool hasPointer = ffPathExists(baseDir->chars, FF_PATHTYPE_FILE);
    ffStrbufSubstrBefore(baseDir, baseLength);
    if (hasPointer) {
        return true;
    }

    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    if (dirp == nullptr) {
        return false;
    }

    bool deployed = false;
    struct dirent* entry;
    while (!deployed && (entry = readdir(dirp)) != nullptr) {
        if (entry->d_type == DT_DIR && entry->d_name[0] != '.') {
            ffStrbufAppendS(baseDir, entry->d_name);
            ffStrbufAppendC(baseDir, '/');
            deployed = getFlatpkgDeployedBranches(baseDir) > 0;
            ffStrbufSubstrBefore(baseDir, baseLength);
        }
    }
    return deployed;
}

static uint32_t getFlatpkgKindPackages(FFstrbuf* baseDir, const char* kind) {
    // baseDir: <store>/
    const uint32_t baseLength = baseDir->length;
    ffStrbufAppendS(baseDir, kind);
    ffStrbufAppendC(baseDir, '/');
    const uint32_t kindLength = baseDir->length;

    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    if (dirp == nullptr) {
        ffStrbufSubstrBefore(baseDir, baseLength);
        return 0;
    }

    const bool isApp = ffStrEquals(kind, "app");
    uint32_t num_elements = 0;
    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (entry->d_type != DT_DIR || entry->d_name[0] == '.') {
            continue;
        }

        // `.Locale` and `.Debug` refs are not real packages, same as flatpak
        if (!isApp) {
            const char* dot = strrchr(entry->d_name, '.');
            if (dot != nullptr && (ffStrEquals(dot + 1, "Locale") || ffStrEquals(dot + 1, "Debug"))) {
                continue;
            }
        }

        ffStrbufAppendS(baseDir, entry->d_name);
        ffStrbufAppendC(baseDir, '/');
        if (isApp) {
            num_elements += getFlatpkgAppDeployed(baseDir) ? 1 : 0;
        } else {
            num_elements += getFlatpkgRuntimePackages(baseDir);
        }
        ffStrbufSubstrBefore(baseDir, kindLength);
    }

    ffStrbufSubstrBefore(baseDir, baseLength);
    return num_elements;
}

static uint32_t getFlatpkgPackages(void) {
    FF_STRBUF_AUTO_DESTROY baseDir = ffStrbufCreate();
    ffStrbufSetStatic(&baseDir, FASTFETCH_TARGET_DIR_ROOT "/var/db/flatpkg/");

    uint32_t num_elements = getFlatpkgKindPackages(&baseDir, "app");
    num_elements += getFlatpkgKindPackages(&baseDir, "runtime");
    return num_elements;
}

void ffDetectPackagesImpl(FFPackagesResult* result, FFPackagesOptions* options) {
    if (FF_PACKAGES_IS_ENABLED(options, FLATPKG)) {
        result->flatpkg = getFlatpkgPackages();
    }
    if (FF_PACKAGES_IS_ENABLED(options, PKG)) {
        result->pkg = getSQLite3Int(FASTFETCH_TARGET_DIR_ROOT "/var/db/pkg/local.sqlite", "SELECT count(*) FROM packages", "pkg");
    }
    if (FF_PACKAGES_IS_ENABLED(options, MPORT)) {
        result->mport = getSQLite3Int(FASTFETCH_TARGET_DIR_ROOT "/var/db/mport/master.db", "SELECT count(*) FROM packages", "mport");
    }
}
