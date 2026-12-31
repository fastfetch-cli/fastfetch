#include "packages.h"
#include "common/strutil.h"

// Harmonybrew installs Homebrew into a fixed prefix on OHOS and exports HOMEBREW_PREFIX
// through `brew shellenv`. Its Cellar and Caskroom layout is the same as Homebrew's.
#define FF_PACKAGES_OHOS_DEFAULT_PREFIX "/storage/Users/currentUser/.harmonybrew"

void ffDetectPackagesImpl(FFPackagesResult* result, FFPackagesOptions* options) {
    if (!FF_PACKAGES_IS_ENABLED(options, BREW))
        return;

    FF_STRBUF_AUTO_DESTROY baseDir = ffStrbufCreate();
    const char* prefix = getenv("HOMEBREW_PREFIX");
    if (ffStrSet(prefix))
        ffStrbufSetS(&baseDir, prefix);
    else
        ffStrbufSetS(&baseDir, FF_PACKAGES_OHOS_DEFAULT_PREFIX);

    uint32_t baseDirLength = baseDir.length;

    ffStrbufAppendS(&baseDir, "/Caskroom");
    result->brewCask += ffPackagesGetNumElements(baseDir.chars, true);
    ffStrbufSubstrBefore(&baseDir, baseDirLength);

    ffStrbufAppendS(&baseDir, "/Cellar");
    result->brew += ffPackagesGetNumElements(baseDir.chars, true);
}
