#include "dotfilemanager.h"
#include "common/io.h"
#include "common/path.h"

static bool hasDirectoryInList(const FFlist* dirs, const char* name) {
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    FF_LIST_FOR_EACH (FFstrbuf, dir, *dirs) {
        ffStrbufSet(&path, dir);
        ffStrbufAppendS(&path, name);
        if (ffPathExists(path.chars, FF_PATHTYPE_DIRECTORY)) {
            return true;
        }
    }
    return false;
}

static bool hasDirectoryInHome(const char* name) {
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    ffStrbufSet(&path, &instance.state.platform.homeDir);
    ffStrbufAppendS(&path, name);
    return ffPathExists(path.chars, FF_PATHTYPE_DIRECTORY);
}

static bool hasExecutable(const char* name) {
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    return ffFindExecutableInPath(name, &path) == nullptr;
}

const char* ffDetectDotfileManager(FFDotfileManagerResult* result) {
    const FFPlatform* platform = &instance.state.platform;

    if (hasExecutable("chezmoi") && hasDirectoryInList(&platform->dataDirs, "chezmoi")) {
        ffStrbufSetS(&result->name, "chezmoi");
        return nullptr;
    }

    if (hasExecutable("yadm") &&
        (hasDirectoryInList(&platform->configDirs, "yadm") ||
            hasDirectoryInList(&platform->dataDirs, "yadm") ||
            hasDirectoryInHome(".yadm"))) {
        ffStrbufSetS(&result->name, "yadm");
        return nullptr;
    }

    if (hasExecutable("git") && (hasDirectoryInHome(".cfg") || hasDirectoryInHome(".git"))) {
        ffStrbufSetS(&result->name, "bare git repository");
        return nullptr;
    }

    return "No supported dotfile manager detected";
}
