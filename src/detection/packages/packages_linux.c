#include "packages.h"
#include "common/debug.h"
#include "common/io.h"
#include "common/mallocHelper.h"
#include "common/parsing.h"
#include "common/properties.h"
#include "common/settings.h"
#include "common/strutil.h"
#include "detection/os/os.h"

#if !FF_HAVE_GLOB
    #include <fnmatch.h>
#else
    #include <glob.h>
#endif

static uint32_t getNumElements(FFstrbuf* baseDir, const char* dirname, bool isdir) {
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, dirname);
    uint32_t num_elements = ffPackagesGetNumElements(baseDir->chars, isdir);
    ffStrbufSubstrBefore(baseDir, baseDirLength);
    return num_elements;
}

static uint32_t getNumStringsImpl(const char* filename, const char* needle) {
    FF_STRBUF_AUTO_DESTROY content = ffStrbufCreate();
    if (!ffReadFileBuffer(filename, &content)) {
        return 0;
    }

    uint32_t count = 0;
    char* iter = content.chars;
    size_t needleLength = strlen(needle);
    while ((iter = memmem(iter, content.length - (size_t) (iter - content.chars), needle, needleLength)) != nullptr) {
        ++count;
        iter += needleLength;
    }

    return count;
}

static uint32_t getNumStrings(FFstrbuf* baseDir, const char* filename, const char* needle, const char* packageId) {
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, filename);

    FF_STRBUF_AUTO_DESTROY cacheDir = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY cacheContent = ffStrbufCreate();

    uint32_t num_elements;
    if (ffPackagesReadCache(&cacheDir, &cacheContent, baseDir->chars, packageId, &num_elements)) {
        ffStrbufSubstrBefore(baseDir, baseDirLength);
        return num_elements;
    }

    num_elements = getNumStringsImpl(baseDir->chars, needle);
    ffStrbufSubstrBefore(baseDir, baseDirLength);

    ffPackagesWriteCache(&cacheDir, &cacheContent, num_elements);

    return num_elements;
}

static uint32_t getDpkgPackages(FFstrbuf* baseDir) {
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, "/var/lib/dpkg/status");

    FF_STRBUF_AUTO_DESTROY cacheDir = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY cacheContent = ffStrbufCreate();

    uint32_t num_elements;
    if (ffPackagesReadCache(&cacheDir, &cacheContent, baseDir->chars, "dpkg", &num_elements)) {
        ffStrbufSubstrBefore(baseDir, baseDirLength);
        return num_elements;
    }

    num_elements = 0;
    FF_STRBUF_AUTO_DESTROY content = ffStrbufCreate();
    if (ffReadFileBuffer(baseDir->chars, &content)) {
        char* line = nullptr;
        size_t len = 0;
        while (ffStrbufGetline(&line, &len, &content)) {
            // Status: <desired action> <error flag> <current status>
            // Count packages whose current status is `installed`, including `hold ok installed`.
            if (ffStrStartsWith(line, "Status: ") && ffStrEndsWith(line, " installed")) {
                ++num_elements;
            }
        }
    }
    ffStrbufSubstrBefore(baseDir, baseDirLength);

    ffPackagesWriteCache(&cacheDir, &cacheContent, num_elements);

    return num_elements;
}

static uint32_t getSQLite3Int(FFstrbuf* baseDir, const char* dbPath, const char* query, const char* packageId) {
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, dbPath);

    FF_STRBUF_AUTO_DESTROY cacheDir = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY cacheContent = ffStrbufCreate();

    uint32_t num_elements;
    if (ffPackagesReadCache(&cacheDir, &cacheContent, baseDir->chars, packageId, &num_elements)) {
        ffStrbufSubstrBefore(baseDir, baseDirLength);
        return num_elements;
    }

    num_elements = (uint32_t) ffSettingsGetSQLite3Int(baseDir->chars, query);
    ffStrbufSubstrBefore(baseDir, baseDirLength);

    ffPackagesWriteCache(&cacheDir, &cacheContent, num_elements);

    return num_elements;
}

static uint32_t countFilesRecursiveImpl(FFstrbuf* baseDirPath, const char* filename) {
    uint32_t baseDirPathLength = baseDirPath->length;

    ffStrbufAppendC(baseDirPath, '/');
    ffStrbufAppendS(baseDirPath, filename);
    bool exists = ffPathExists(baseDirPath->chars, FF_PATHTYPE_FILE);
    ffStrbufSubstrBefore(baseDirPath, baseDirPathLength);
    if (exists) {
        return 1;
    }

    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDirPath->chars);
    if (dirp == nullptr) {
        return 0;
    }

    ffStrbufAppendC(baseDirPath, '/');
    baseDirPathLength = baseDirPath->length;

    uint32_t sum = 0;

    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        // According to the PMS, neither category nor package name can begin with '.', so no need to check for . or .. specifically
        if (entry->d_type != DT_DIR || entry->d_name[0] == '.') {
            continue;
        }

        ffStrbufAppendS(baseDirPath, entry->d_name);
        sum += countFilesRecursiveImpl(baseDirPath, filename);
        ffStrbufSubstrBefore(baseDirPath, baseDirPathLength);
    }

    return sum;
}

static uint32_t countFilesRecursive(FFstrbuf* baseDir, const char* dirname, const char* filename) {
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, dirname);
    uint32_t sum = countFilesRecursiveImpl(baseDir, filename);
    ffStrbufSubstrBefore(baseDir, baseDirLength);
    return sum;
}

static uint32_t getNumAppImages(FFstrbuf* baseDir, const char* dirname) {
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, dirname);
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    ffStrbufSubstrBefore(baseDir, baseDirLength);
    if (dirp == nullptr) {
        return 0;
    }

    FFNativeFD dirFd = dirfd(dirp);

    uint32_t count = 0;
    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        // Only regular files and symlinks are candidates: reading a FIFO or a socket in these
        // directories would block the module forever.
        if (entry->d_name[0] == '.' ||
            (entry->d_type != DT_UNKNOWN && entry->d_type != DT_REG && entry->d_type != DT_LNK)) {
            continue;
        }
        uint8_t header[11];
        if (ffReadFileDataRelative(dirFd, entry->d_name, sizeof(header), header) != (ssize_t) sizeof(header)) {
            continue;
        }

        // Type 1 AppImages SHOULD carry the magic 0x414901 and type 2 AppImages MUST carry 0x414902 at
        // offset 8, which lands on the EI_ABIVERSION and EI_PAD bytes of the ELF identification. The
        // AppImage spec forbids relying on the file name extension, so the magic is the only reliable
        // signal an AppImage is one -- many tools install them without any extension.
        if (header[0] == 0x7F && header[1] == 'E' && header[2] == 'L' && header[3] == 'F' &&
            header[8] == 'A' && header[9] == 'I' && (header[10] == 1 || header[10] == 2)) {
            ++count;
        }
    }
    return count;
}

static uint32_t getXBPSImpl(FFstrbuf* baseDir) {
    FF_AUTO_CLOSE_DIR DIR* dir = opendir(baseDir->chars);
    if (dir == nullptr) {
        return 0;
    }

    uint32_t result = 0;

    struct dirent* entry;
    while ((entry = readdir(dir)) != nullptr) {
        if (entry->d_type != DT_REG || !ffStrStartsWithIgnCase(entry->d_name, "pkgdb-")) {
            continue;
        }

        ffStrbufAppendC(baseDir, '/');
        ffStrbufAppendS(baseDir, entry->d_name);
        result = getNumStringsImpl(baseDir->chars, "<string>installed</string>");
        break;
    }

    return result;
}

static uint32_t getXBPS(FFstrbuf* baseDir, const char* dirname) {
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, dirname);
    uint32_t result = getXBPSImpl(baseDir);
    ffStrbufSubstrBefore(baseDir, baseDirLength);
    return result;
}

static uint32_t getSnap(FFstrbuf* baseDir) {
    uint32_t result = getNumElements(baseDir, "/snap", true);

    if (result == 0) {
        result = getNumElements(baseDir, "/var/lib/snapd/snap", true);
    }

    // Accounting for the /snap/bin folder
    return result > 0 ? result - 1 : 0;
}

#ifdef FF_HAVE_RPM
    #include "common/library.h"
    #include <rpm/rpmlib.h>
    #include <rpm/rpmts.h>
    #include <rpm/rpmdb.h>
    #include <rpm/rpmlog.h>

static uint32_t getRpmFromLibrpm(void) {
    FF_LIBRARY_LOAD(rpm, 0, "librpm" FF_LIBRARY_EXTENSION, 12)
    FF_LIBRARY_LOAD_SYMBOL(rpm, rpmReadConfigFiles, 0)
    FF_LIBRARY_LOAD_SYMBOL(rpm, rpmtsCreate, 0)
    FF_LIBRARY_LOAD_SYMBOL(rpm, rpmtsInitIterator, 0)
    FF_LIBRARY_LOAD_SYMBOL(rpm, rpmdbGetIteratorCount, 0)
    FF_LIBRARY_LOAD_SYMBOL(rpm, rpmdbFreeIterator, 0)
    FF_LIBRARY_LOAD_SYMBOL(rpm, rpmtsFree, 0)
    FF_LIBRARY_LOAD_SYMBOL(rpm, rpmlogSetMask, 0)

    // Don't print any error messages
    ffrpmlogSetMask(RPMLOG_MASK(RPMLOG_EMERG));

    if (ffrpmReadConfigFiles(nullptr, nullptr) != 0) {
        return 0;
    }

    rpmts ts = ffrpmtsCreate();
    if (ts == nullptr) {
        return 0;
    }

    rpmdbMatchIterator mi = ffrpmtsInitIterator(ts, RPMDBI_LABEL, nullptr, 0);
    if (mi == nullptr) {
        ffrpmtsFree(ts);
        return 0;
    }

    int count = ffrpmdbGetIteratorCount(mi);

    ffrpmdbFreeIterator(mi);

    // Exclude the virtual `gpg-pubkey` packages
    mi = ffrpmtsInitIterator(ts, RPMDBI_NAME, "gpg-pubkey", 0);
    if (mi != nullptr) {
        count -= ffrpmdbGetIteratorCount(mi);
        ffrpmdbFreeIterator(mi);
    }

    ffrpmtsFree(ts);

    return count > 0 ? (uint32_t) count : 0;
}

#endif // FF_HAVE_RPM

static uint32_t getAMPackages(FFstrbuf* baseDir) {
    uint32_t baseLength = baseDir->length;
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    if (!dirp) {
        return 0;
    }

    uint32_t result = 0;
    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (entry->d_name[0] == '.') {
            continue;
        }
        if (entry->d_type == DT_DIR) {
            ffStrbufAppendF(baseDir, "/%s/remove", entry->d_name);
            if (ffPathExists(baseDir->chars, FF_PATHTYPE_FILE)) {
                ++result;
            }
            ffStrbufSubstrBefore(baseDir, baseLength);
        }
    }
    return result;
}

static uint32_t getAMSystem(FFstrbuf* baseDir) {
    // #771
    uint32_t baseDirLength = baseDir->length;

    ffStrbufAppendS(baseDir, "/opt");
    uint32_t optDirLength = baseDir->length;

    uint32_t result = 0;

    ffStrbufAppendS(baseDir, "/am/APP-MANAGER");
    if (ffPathExists(baseDir->chars, FF_PATHTYPE_FILE)) {
        ++result; // `am` itself is counted as a package too
        ffStrbufSubstrBefore(baseDir, optDirLength);
        result = getAMPackages(baseDir);
    }

    ffStrbufSubstrBefore(baseDir, baseDirLength);
    return result;
}

static uint32_t getAMUser(void) {
    if (instance.state.platform.configDirs.length == 0) {
        return 0;
    }

    // check if $XDG_CONFIG_HOME/appman/appman-config exists
    FFstrbuf* baseDir = FF_LIST_FIRST(FFstrbuf, instance.state.platform.configDirs);
    uint32_t baseLen = baseDir->length;
    ffStrbufAppendS(baseDir, "appman/appman-config");
    FF_STRBUF_AUTO_DESTROY packagesPath = ffStrbufCreate();
    if (ffReadFileBuffer(baseDir->chars, &packagesPath)) {
        ffStrbufTrimRightSpace(&packagesPath);
    }
    ffStrbufSubstrBefore(baseDir, baseLen);

    return packagesPath.length > 0 ? getAMPackages(&packagesPath) : 0;
}

static int compareHash(const void* a, const void* b) {
    return memcmp(a, b, 32);
}

static uint32_t getGuixPackagesImpl(char* filename) {
    FF_STRBUF_AUTO_DESTROY content = ffStrbufCreate();
    if (!ffAppendFileBuffer(filename, &content)) {
        return 0;
    }

    // Count number of unique /gnu/store/ paths in PROFILE/manifest based on their hash value.
    // Contains packages explicitly installed and their propagated inputs.
    char* pend = content.chars;

    for (const char* pattern = content.chars; (pattern = strstr(pattern, "/gnu/store/")); pattern += 32) {
        pattern += strlen("/gnu/store/");
        if (content.chars + content.length - pattern < 32) {
            break;
        }
        memmove(pend, pattern, 32);
        pend += 32;
    }

    if (pend == content.chars) {
        return 0;
    }

    qsort(content.chars, (size_t) (pend - content.chars) / 32, 32, compareHash);

    uint32_t count = 1;
    for (const char* p = content.chars + 32; p < pend; p += 32) {
        count += compareHash(p - 32, p) != 0;
    }

    return count;
}

static uint32_t getGuixPackages(FFstrbuf* baseDir, const char* dirname) {
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, dirname);
    ffStrbufAppendS(baseDir, "/manifest");
    uint32_t num_elements = getGuixPackagesImpl(baseDir->chars);
    ffStrbufSubstrBefore(baseDir, baseDirLength);
    return num_elements;
}

static inline uint32_t getFlatpakRuntimePackagesArch(FFstrbuf* baseDir) {
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    if (dirp == nullptr) {
        return 0;
    }

    uint32_t num_elements = 0;

    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (entry->d_type == DT_DIR && entry->d_name[0] != '.') {
            num_elements += getNumElements(baseDir, entry->d_name, true);
        }
    }

    return num_elements;
}

static inline uint32_t getFlatpakRuntimePackages(FFstrbuf* baseDir) {
    ffStrbufAppendS(baseDir, "runtime/");
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    if (dirp == nullptr) {
        return 0;
    }

    uint32_t runtimeDirLength = baseDir->length;
    uint32_t num_elements = 0;

    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (entry->d_type == DT_DIR && entry->d_name[0] != '.') {
            // `flatpak list` ignores `.Locale` and `.Debug` packages, and maybe others
            const char* dot = strrchr(entry->d_name, '.');
            if (__builtin_expect(!dot, false)) {
                continue;
            }
            dot++;

            if (ffStrEquals(dot, "Locale") || ffStrEquals(dot, "Debug")) {
                continue;
            }

            ffStrbufAppendS(baseDir, entry->d_name);
            ffStrbufAppendC(baseDir, '/');
            num_elements += getFlatpakRuntimePackagesArch(baseDir);
            ffStrbufSubstrBefore(baseDir, runtimeDirLength);
        }
    }

    return num_elements;
}

static inline uint32_t getFlatpakAppPackages(FFstrbuf* baseDir) {
    ffStrbufAppendS(baseDir, "app/");
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    if (dirp == nullptr) {
        return 0;
    }

    uint32_t appDirLength = baseDir->length;
    uint32_t num_elements = 0;

    struct dirent* entry;
    while ((entry = readdir(dirp)) != nullptr) {
        if (entry->d_type == DT_DIR && entry->d_name[0] != '.') {
            ffStrbufAppendS(baseDir, entry->d_name);
            ffStrbufAppendS(baseDir, "/current");
            if (ffPathExists(baseDir->chars, FF_PATHTYPE_ANY)) { // Exclude deleted apps, #1856
                ++num_elements;
            }
            ffStrbufSubstrBefore(baseDir, appDirLength);
        }
    }
    return num_elements;
}

static uint32_t getFlatpakPackages(FFstrbuf* baseDir, const char* dirname) {
    uint32_t num_elements = 0;
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, dirname);
    ffStrbufAppendS(baseDir, "/flatpak/");
    uint32_t flatpakDirLength = baseDir->length;

    num_elements += getFlatpakAppPackages(baseDir);
    ffStrbufSubstrBefore(baseDir, flatpakDirLength);

    num_elements += getFlatpakRuntimePackages(baseDir);

    ffStrbufSubstrBefore(baseDir, baseDirLength);

    return num_elements;
}

typedef struct PacmanConfig {
    const char* baseDir;
    FFstrbuf* dbPath;
    FFstrbuf* rootDir;
    bool inOptions;
} PacmanConfig;

static bool readPacmanConfig(PacmanConfig* config, const char* filename, unsigned depth);

static int comparePacmanPaths(const void* left, const void* right) {
#if !FF_HAVE_GLOB
    return ffStrbufComp(left, right);
#else
    return strcmp(*(const char* const*) left, *(const char* const*) right);
#endif
}

static bool readPacmanInclude(PacmanConfig* config, const char* value, unsigned depth) {
#if !FF_HAVE_GLOB
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreateF("%s%s", *value == '/' ? config->baseDir : "", value);
    const char* slash = strrchr(value, '/');
    const char* pattern = slash ? slash + 1 : value;
    if (!strpbrk(pattern, "*?[\\")) {
        return readPacmanConfig(config, path.chars, depth);
    }

    ffStrbufSubstrBefore(&path, path.length - (uint32_t) strlen(pattern));
    FF_AUTO_CLOSE_DIR DIR* dir = opendir(path.length ? path.chars : ".");
    if (!dir) {
        return true;
    }

    FF_LIST_AUTO_DESTROY matches = ffListCreate();
    struct dirent* entry;
    while ((entry = readdir(dir)) != nullptr) {
        if (fnmatch(pattern, entry->d_name, FNM_PERIOD) == 0) {
            ffStrbufInitF(FF_LIST_ADD(FFstrbuf, matches), "%s%s", path.chars, entry->d_name);
        }
    }
    if (matches.length > 1) {
        ffListSort(&matches, sizeof(FFstrbuf), comparePacmanPaths);
    }
    bool keepReading = true;
    FF_LIST_FOR_EACH (FFstrbuf, match, matches) {
        if (keepReading) {
            keepReading = readPacmanConfig(config, match->chars, depth);
        }
        ffStrbufDestroy(match);
    }
    return keepReading;
#else
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    if (*value == '/') {
        for (const char* ch = config->baseDir; *ch; ++ch) {
            if (ffStrContainsC("*?[\\", *ch)) {
                ffStrbufAppendC(&path, '\\');
            }
            ffStrbufAppendC(&path, *ch);
        }
    }
    ffStrbufAppendS(&path, value);

    glob_t matches = {};
    int status = glob(path.chars, GLOB_NOSORT, nullptr, &matches);
    if (status != 0) {
        if (status != GLOB_NOMATCH) {
            FF_DEBUG("glob(\"%s\") failed: %d", path.chars, status);
        }
        globfree(&matches);
        return true;
    }
    if (matches.gl_pathc > 1) {
        qsort(matches.gl_pathv, matches.gl_pathc, sizeof(*matches.gl_pathv), comparePacmanPaths);
    }
    bool keepReading = true;
    for (size_t i = 0; i < matches.gl_pathc; ++i) {
        if (!readPacmanConfig(config, matches.gl_pathv[i], depth)) {
            keepReading = false;
            break;
        }
    }
    globfree(&matches);
    return keepReading;
#endif
}

// Includes inherit the current section and may change it for subsequent lines.
// Return false to stop scanning all files once DBPath or the depth limit is reached.
static bool readPacmanConfig(PacmanConfig* config, const char* filename, unsigned depth) {
    FF_AUTO_CLOSE_FILE FILE* file = fopen(filename, "r");
    if (!file) {
        return true;
    }

    FF_AUTO_FREE char* line = nullptr;
    size_t capacity = 0;
    ssize_t length;
    while ((length = getline(&line, &capacity, file)) >= 0) {
        while (length > 0 && isspace((unsigned char) line[length - 1])) {
            line[--length] = '\0';
        }
        char* key = line + strspn(line, " \t");
        if (*key == '[') {
            config->inOptions = ffStrEquals(key, "[options]");
            continue;
        }
        if (*key == '#') {
            continue;
        }

        char* keyEnd = key + strcspn(key, " \t=");
        char* value = keyEnd + strspn(keyEnd, " \t");
        if (*value != '=') {
            continue;
        }
        *keyEnd = '\0';
        ++value;
        value += strspn(value, " \t");
        if (!*value) {
            continue;
        }

        if (ffStrEquals(key, "Include")) {
            if (depth == 10) { // pacman's maximum include depth
                return false;
            }
            if (!readPacmanInclude(config, value, depth + 1)) {
                return false;
            }
            continue;
        }
        if (!config->inOptions) {
            continue;
        }
        if (ffStrEquals(key, "DBPath")) {
            // pacman uses the first DBPath, regardless of RootDir.
            ffStrbufSetS(config->dbPath, value);
            return false;
        }
        if (ffStrEquals(key, "RootDir") && !config->rootDir->length) {
            ffStrbufSetS(config->rootDir, value);
        }
    }
    return true;
}

static uint32_t getPacman(FFstrbuf* baseDir) {
    FF_STRBUF_AUTO_DESTROY dbPath = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY rootDir = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY filename = ffStrbufCreateF("%s/etc/pacman.conf", baseDir->chars);
    PacmanConfig config = { .baseDir = baseDir->chars, .dbPath = &dbPath, .rootDir = &rootDir };
    readPacmanConfig(&config, filename.chars, 0);

    if (dbPath.length) {
        ffStrbufEnsureEndsWithC(&dbPath, '/');
        ffStrbufAppendS(&dbPath, "local");
        return getNumElements(baseDir, dbPath.chars, true);
    }

    ffStrbufEnsureEndsWithC(&rootDir, '/');
    ffStrbufAppendS(&rootDir, "var/lib/pacman/local");
    return getNumElements(baseDir, rootDir.chars, true);
}

static uint32_t getEmergePackagesImpl(FFstrbuf* baseDir) {
    FF_AUTO_CLOSE_DIR DIR* dirp = opendir(baseDir->chars);
    if (dirp == nullptr)
        return 0;

    uint32_t result = 0;

    struct dirent *entry;
    while ((entry = readdir(dirp)) != nullptr)
    {
        if (entry->d_type != DT_DIR || entry->d_name[0] == '.')
            continue;

        result += getNumElements(baseDir, entry->d_name, true);
    }
    return result;
}

static uint32_t getEmergePackages(FFstrbuf* baseDir, const char* dirname) {
    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, dirname);
    ffStrbufAppendC(baseDir, '/');
    uint32_t result = getEmergePackagesImpl(baseDir);
    ffStrbufSubstrBefore(baseDir, baseDirLength);
    return result;
}

static void getPackageCounts(FFstrbuf* baseDir, FFPackagesResult* packageCounts, FFPackagesOptions* options) {
    if (FF_PACKAGES_IS_ENABLED(options, APK)) {
        packageCounts->apk += getNumStrings(baseDir, "/lib/apk/db/installed", "C:Q", "apk");
    }
    if (FF_PACKAGES_IS_ENABLED(options, CRUX)) {
        packageCounts->crux += getNumStrings(baseDir, "/var/lib/pkg/db", "\n\n", "crux");
    }
    if (FF_PACKAGES_IS_ENABLED(options, DPKG)) {
        packageCounts->dpkg += getDpkgPackages(baseDir);
    }
    if (FF_PACKAGES_IS_ENABLED(options, LPKG)) {
        packageCounts->lpkg += getNumStrings(baseDir, "/opt/Loc-OS-LPKG/installed-lpkg/Listinstalled-lpkg.list", "\n", "lpkg");
    }
    if (FF_PACKAGES_IS_ENABLED(options, EMERGE)) {
        packageCounts->emerge += getEmergePackages(baseDir, "/var/db/pkg");
    }
    if (FF_PACKAGES_IS_ENABLED(options, EOPKG)) {
        packageCounts->eopkg += getNumElements(baseDir, "/var/lib/eopkg/package", true);
    }
    if (FF_PACKAGES_IS_ENABLED(options, FLATPAK)) {
        packageCounts->flatpakSystem += getFlatpakPackages(baseDir, "/var/lib");
    }
    if (FF_PACKAGES_IS_ENABLED(options, KISS)) {
        packageCounts->kiss += getNumElements(baseDir, "/var/db/kiss/installed", true);
    }
    if (FF_PACKAGES_IS_ENABLED(options, NIX)) {
        packageCounts->nixDefault += ffPackagesGetNix(baseDir, "/nix/var/nix/profiles/default");
        packageCounts->nixSystem += ffPackagesGetNix(baseDir, "/run/current-system");
    }
    if (FF_PACKAGES_IS_ENABLED(options, PACMAN)) {
        packageCounts->pacman += getPacman(baseDir);
    }
    if (FF_PACKAGES_IS_ENABLED(options, LPKGBUILD)) {
        packageCounts->lpkgbuild += getNumElements(baseDir, "/opt/Loc-OS-LPKG/lpkgbuild/remove", false);
    }
    if (FF_PACKAGES_IS_ENABLED(options, PKGTOOL)) {
        packageCounts->pkgtool += getNumElements(baseDir, "/var/log/packages", false);
    }
    if (FF_PACKAGES_IS_ENABLED(options, PORG)) {
        packageCounts->porg += getNumElements(baseDir, "/var/log/porg", false);
    }
    if (FF_PACKAGES_IS_ENABLED(options, RPM)) {
        // Exclude the virtual `gpg-pubkey` packages. The `Sigmd5` table doesn't contain them either, but lacks packages in RPM v6 format
        packageCounts->rpm += getSQLite3Int(baseDir, "/var/lib/rpm/rpmdb.sqlite", "SELECT count(*) FROM Name WHERE key != 'gpg-pubkey'", "rpm");
    }
    if (FF_PACKAGES_IS_ENABLED(options, RUM)) {
        packageCounts->rum += getSQLite3Int(baseDir, "/var/lib/rakuos/rum-rpmdb/rpmdb.sqlite", "SELECT count(*) FROM Name WHERE key != 'gpg-pubkey'", "rum");
    }
    if (FF_PACKAGES_IS_ENABLED(options, SNAP)) {
        packageCounts->snap += getSnap(baseDir);
    }
    if (FF_PACKAGES_IS_ENABLED(options, TCE)) {
        // tce-status -i lists the startup scripts and marker files for loaded extensions.
        packageCounts->tce += getNumElements(baseDir, "/usr/local/tce.installed", false);
    }
    if (FF_PACKAGES_IS_ENABLED(options, XBPS)) {
        packageCounts->xbps += getXBPS(baseDir, "/var/db/xbps");
    }
    if (FF_PACKAGES_IS_ENABLED(options, BREW)) {
        packageCounts->brewCask += getNumElements(baseDir, "/home/linuxbrew/.linuxbrew/Caskroom", true);
        packageCounts->brew += getNumElements(baseDir, "/home/linuxbrew/.linuxbrew/Cellar", true);
    }
    if (FF_PACKAGES_IS_ENABLED(options, PALUDIS)) {
        packageCounts->paludis += countFilesRecursive(baseDir, "/var/db/paludis/repositories", "environment.bz2");
    }
    if (FF_PACKAGES_IS_ENABLED(options, OPKG)) {
        packageCounts->opkg += getNumStrings(baseDir, "/usr/lib/opkg/status", "Package:", "opkg"); // openwrt
    }
    if (FF_PACKAGES_IS_ENABLED(options, AM)) {
        packageCounts->amSystem = getAMSystem(baseDir);
    }
    if (FF_PACKAGES_IS_ENABLED(options, SORCERY)) {
        packageCounts->sorcery += getNumStrings(baseDir, "/var/state/sorcery/packages", ":installed:", "sorcery");
    }
    if (FF_PACKAGES_IS_ENABLED(options, GUIX)) {
        packageCounts->guixSystem += getGuixPackages(baseDir, "/run/current-system/profile");
    }
    if (FF_PACKAGES_IS_ENABLED(options, LINGLONG)) {
        packageCounts->linglong += getNumElements(baseDir, "/var/lib/linglong/layers", true);
    }
    if (FF_PACKAGES_IS_ENABLED(options, PACSTALL)) {
        packageCounts->pacstall += getNumElements(baseDir, "/var/lib/pacstall/metadata", false);
    }
    if (FF_PACKAGES_IS_ENABLED(options, PISI)) {
        packageCounts->pisi += getNumElements(baseDir, "/var/lib/pisi/package", true);
    }
    if (FF_PACKAGES_IS_ENABLED(options, PKGSRC)) {
        packageCounts->pkgsrc += getNumElements(baseDir, "/usr/pkg/pkgdb", DT_DIR);
    }
    if (FF_PACKAGES_IS_ENABLED(options, MOSS)) {
        packageCounts->moss += getSQLite3Int(baseDir, "/.moss/db/state", "SELECT COUNT(*) FROM state_selections WHERE state_id = (SELECT MAX(id) FROM state)", "moss");
    }
    if (FF_PACKAGES_IS_ENABLED(options, CARDS)) {
        packageCounts->cards += getNumElements(baseDir, "/var/lib/pkg/DB", true);
    }
}

static void getPackageCountsRegular(FFstrbuf* baseDir, FFPackagesResult* packageCounts, FFPackagesOptions* options) {
    getPackageCounts(baseDir, packageCounts, options);

    if (FF_PACKAGES_IS_ENABLED(options, PACMAN)) {
        uint32_t baseDirLength = baseDir->length;
        ffStrbufAppendS(baseDir, FASTFETCH_TARGET_DIR_ETC "/pacman-mirrors.conf");
        if (ffParsePropFile(baseDir->chars, "Branch =", &packageCounts->pacmanBranch) && packageCounts->pacmanBranch.length == 0) {
            ffStrbufAppendS(&packageCounts->pacmanBranch, "stable");
        }
        ffStrbufSubstrBefore(baseDir, baseDirLength);
    }
}

static void getPackageCountsBedrock(FFstrbuf* baseDir, FFPackagesResult* packageCounts, FFPackagesOptions* options) {
    uint32_t baseDirLength = baseDir->length;

    ffStrbufAppendS(baseDir, "/bedrock/strata");

    FF_AUTO_CLOSE_DIR DIR* dir = opendir(baseDir->chars);
    if (dir == nullptr) {
        ffStrbufSubstrBefore(baseDir, baseDirLength);
        return;
    }

    ffStrbufAppendC(baseDir, '/');
    uint32_t baseDirLength2 = baseDir->length;

    struct dirent* entry;
    while ((entry = readdir(dir)) != nullptr) {
        if (entry->d_type != DT_DIR) {
            continue;
        }
        if (entry->d_name[0] == '.') {
            continue;
        }

        ffStrbufAppendS(baseDir, entry->d_name);
        getPackageCounts(baseDir, packageCounts, options);
        ffStrbufSubstrBefore(baseDir, baseDirLength2);
    }

    ffStrbufSubstrBefore(baseDir, baseDirLength);
}

static uint32_t getInstallReleasePackages(FFstrbuf* baseDir) {
    uint32_t result = 0;

    uint32_t baseDirLength = baseDir->length;
    ffStrbufAppendS(baseDir, ".config/install_release/state.json");
    if (ffPathExists(baseDir->chars, FF_PATHTYPE_ANY)) {
        yyjson_doc* doc = yyjson_read_file(baseDir->chars, YYJSON_READ_NOFLAG, nullptr, nullptr);
        if (doc != nullptr) {
            yyjson_val* root = yyjson_doc_get_root(doc);
            if (yyjson_is_obj(root)) {
                result = (uint32_t) yyjson_obj_size(root);
            }
            yyjson_doc_free(doc);
        }
    }
    ffStrbufSubstrBefore(baseDir, baseDirLength);
    return result;
}

void ffDetectPackagesImpl(FFPackagesResult* result, FFPackagesOptions* options) {
    FF_STRBUF_AUTO_DESTROY baseDir = ffStrbufCreateA(512);
    ffStrbufAppendS(&baseDir, FASTFETCH_TARGET_DIR_ROOT);

    if (ffStrbufIgnCaseEqualS(&ffDetectOS()->id, "bedrock")) {
        getPackageCountsBedrock(&baseDir, result, options);
    } else {
        getPackageCountsRegular(&baseDir, result, options);
    }

// If SQL failed, we can still try with librpm.
// This is needed on openSUSE, which seems to use a proprietary database file
// This method doesn't work on bedrock, so we do it here.
#ifdef FF_HAVE_RPM
    if (FF_PACKAGES_IS_ENABLED(options, RPM) && result->rpm == 0) {
        result->rpm = getRpmFromLibrpm();
    }
#endif

    ffStrbufSet(&baseDir, &instance.state.platform.homeDir);
    if (FF_PACKAGES_IS_ENABLED(options, NIX)) {
        result->nixUser += ffPackagesGetNixUser();
    }

    if (FF_PACKAGES_IS_ENABLED(options, GUIX)) {
        result->guixUser += getGuixPackages(&baseDir, ".guix-profile");
        result->guixHome += getGuixPackages(&baseDir, ".guix-home/profile");
    }

    if (FF_PACKAGES_IS_ENABLED(options, FLATPAK)) {
        result->flatpakUser = getFlatpakPackages(&baseDir, "/.local/share");
    }

    if (FF_PACKAGES_IS_ENABLED(options, AM)) {
        result->amUser = getAMUser();
    }

    if (FF_PACKAGES_IS_ENABLED(options, SOAR)) {
        result->soar += getSQLite3Int(&baseDir, ".local/share/soar/db/soar.db", "SELECT COUNT(DISTINCT pkg_id || pkg_name) FROM packages WHERE is_installed = true", "soar");
    }

    if (FF_PACKAGES_IS_ENABLED(options, APPIMAGE)) {
        result->appimage += getNumAppImages(&baseDir, "/AppImages");
        result->appimage += getNumAppImages(&baseDir, "/Applications");
    }

    if (FF_PACKAGES_IS_ENABLED(options, INSTALLRELEASE)) {
        result->installrelease = getInstallReleasePackages(&baseDir);
    }
}
