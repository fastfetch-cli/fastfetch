#include "wallpaper.h"
#include "common/debug.h"
#include "common/io.h"
#include "common/path.h"
#include "common/processing.h"
#include "common/settings.h"
#include "common/strutil.h"
#include "detection/displayserver/displayserver.h"
#include "detection/gtk_qt/gtk_qt.h"

#include <stdlib.h>

#ifndef __ANDROID__
    #include <dirent.h>
    #include <sys/stat.h>
    #include <unistd.h>
    #if FF_HAVE_GLOB
        #include <glob.h>
    #endif
#endif

static void addWallpaperResult(FFlist* results, const char* name, const char* path) {
    FFWallpaperResult* entry = FF_LIST_ADD(FFWallpaperResult, *results);
    ffStrbufInitS(&entry->monitorName, name ? name : "");
    ffStrbufInitS(&entry->path, path);
    ffStrbufInit(&entry->name);
}

static void addResultForAllDisplays(FFlist* results, const FFDisplayServerResult* wm, const char* path) {
    if (wm->displays.length) {
        FF_LIST_FOR_EACH (FFDisplayResult, display, wm->displays) {
            addWallpaperResult(results, display->name.chars, path);
        }
    } else {
        addWallpaperResult(results, "", path);
    }
}

#ifndef __ANDROID__
static inline void wrapYyjsonFree(yyjson_doc** doc) {
    if (*doc) {
        yyjson_doc_free(*doc);
    }
}

static void addWallpaperResultWithPath(FFlist* results, const char* name, const char* path) {
    FFWallpaperResult* entry = FF_LIST_ADD(FFWallpaperResult, *results);
    ffStrbufInitS(&entry->monitorName, name ? name : "");
    ffStrbufInit(&entry->path);
    ffStrbufInit(&entry->name);
    if (ffIsAbsolutePath(path)) {
        ffStrbufAppendS(&entry->path, path);
    } else {
        char* resolved = realpath(path, nullptr);
        if (resolved) {
            ffStrbufAppendS(&entry->path, resolved);
            free(resolved);
        } else {
            ffStrbufAppendS(&entry->path, path);
        }
    }
}

static const char* detectAwww(FFlist* results) {
    FF_STRBUF_AUTO_DESTROY exe = ffStrbufCreate();
    if (ffFindExecutableInPath("awww", &exe) != nullptr) {
        return "awww executable not found";
    }

    // Check the default namespace socket first, because `awww query` retries failed
    // socket connections for ~400 ms when awww-daemon is not running.
    const char* runtimeDir = getenv("XDG_RUNTIME_DIR");
    FF_STRBUF_AUTO_DESTROY socketPath = ffStrbufCreate();
    if (ffStrSet(runtimeDir)) {
        ffStrbufAppendS(&socketPath, runtimeDir);
    } else {
        ffStrbufAppendF(&socketPath, "/run/user/%u", (unsigned) getuid());
    }
    ffStrbufAppendC(&socketPath, '/');
    const char* waylandDisplay = getenv("WAYLAND_DISPLAY");
    if (ffStrSet(waylandDisplay)) {
        const char* slash = strrchr(waylandDisplay, '/');
        ffStrbufAppendS(&socketPath, slash ? slash + 1 : waylandDisplay);
    } else {
        ffStrbufAppendS(&socketPath, "wayland-0");
    }
    ffStrbufAppendS(&socketPath, "-awww-daemon.sock");
    if (!ffPathExists(socketPath.chars, FF_PATHTYPE_ANY)) {
        return "awww daemon socket not found";
    }

    FF_STRBUF_AUTO_DESTROY output = ffStrbufCreate();
    if (ffProcessAppendStdOut(&output, (char* const[]){ exe.chars, "query", "-j", nullptr }) != nullptr) {
        return "Failed to execute awww query";
    }

    [[gnu::cleanup(wrapYyjsonFree)]] yyjson_doc* doc = yyjson_read_opts(output.chars, output.length, YYJSON_READ_NOFLAG, nullptr, nullptr);
    if (!doc) {
        return "Failed to parse JSON output of awww query";
    }

    yyjson_val* const root = yyjson_doc_get_root(doc);
    if (!yyjson_is_obj(root)) {
        return "Invalid JSON root in awww query output";
    }

    uint32_t added = 0;
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (root, idx, max, key, val) {
        if (!yyjson_is_arr(val)) {
            continue;
        }
        yyjson_val* item;
        size_t arrIdx, arrMax;
        yyjson_arr_foreach (val, arrIdx, arrMax, item) {
            yyjson_val* displaying = yyjson_obj_get(item, "displaying");
            yyjson_val* imageVal = yyjson_is_obj(displaying) ? yyjson_obj_get(displaying, "image") : nullptr;
            if (!yyjson_is_str(imageVal)) {
                continue;
            }
            const char* img = unsafe_yyjson_get_str(imageVal);
            if (!img[0]) {
                continue;
            }
            yyjson_val* nameVal = yyjson_obj_get(item, "name");
            const char* name = yyjson_is_str(nameVal) ? unsafe_yyjson_get_str(nameVal) : "";
            addWallpaperResultWithPath(results, name, img);
            ++added;
        }
    }

    return added ? nullptr : "awww query reported no wallpaper images";
}

static char* trimInPlace(char* str) {
    while (*str == ' ' || *str == '\t' || *str == '\r') {
        ++str;
    }
    size_t len = strlen(str);
    while (len && (str[len - 1] == ' ' || str[len - 1] == '\t' || str[len - 1] == '\r')) {
        str[--len] = '\0';
    }
    return str;
}

static char* unquoteInPlace(char* str) {
    size_t len = strlen(str);
    if (len >= 2 && ((str[0] == '"' && str[len - 1] == '"') || (str[0] == '\'' && str[len - 1] == '\''))) {
        str[len - 1] = '\0';
        memmove(str, str + 1, len - 1);
    }
    return str;
}

static char* normalizeConfigValue(char* value) {
    value = trimInPlace(value);
    size_t len = strlen(value);
    if (len && value[len - 1] == ';') {
        value[len - 1] = '\0';
        value = trimInPlace(value);
    }
    return unquoteInPlace(value);
}

static bool expandTilde(const char* raw, FFstrbuf* out) {
    if (raw[0] != '~') {
        ffStrbufSetS(out, raw);
        return true;
    }
    if (raw[1] != '/' && raw[1] != '\0') {
        return false;
    }
    ffStrbufSet(out, &instance.state.platform.homeDir); // ends with '/'
    if (raw[1] == '/') {
        ffStrbufAppendS(out, raw + 2);
    }
    return true;
}

static bool resolveExistingWallpaperFile(const char* raw, FFstrbuf* out) {
    FF_STRBUF_AUTO_DESTROY expanded = ffStrbufCreate();
    if (!expandTilde(raw, &expanded) || expanded.length == 0) {
        return false;
    }

    struct stat st;
    if (stat(expanded.chars, &st) != 0 || !S_ISREG(st.st_mode)) {
        return false;
    }

    char* resolved = realpath(expanded.chars, nullptr);
    if (resolved) {
        ffStrbufSetS(out, resolved);
        free(resolved);
    } else {
        ffStrbufSet(out, &expanded);
    }
    return true;
}

static void parseHyprpaperConfigFile(const char* configPath, FFlist* blocks, int depth) {
    if (depth > 4) {
        return;
    }

    FF_STRBUF_AUTO_DESTROY content = ffStrbufCreate();
    if (!ffReadFileBuffer(configPath, &content)) {
        return;
    }

    FF_STRBUF_AUTO_DESTROY monitor = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY wallpaperPath = ffStrbufCreate();
    bool inBlock = false;

    char* cursor = content.chars;
    while (*cursor) {
        char* line = cursor;
        char* newline = strchr(cursor, '\n');
        if (newline) {
            *newline = '\0';
            cursor = newline + 1;
        } else {
            cursor = line + strlen(line);
        }

        char* comment = strchr(line, '#');
        if (comment) {
            *comment = '\0';
        }

        line = trimInPlace(line);
        if (!*line) {
            continue;
        }

        if (inBlock) {
            if (line[0] == '}') {
                if (wallpaperPath.length) {
                    FFWallpaperResult* block = FF_LIST_ADD(FFWallpaperResult, *blocks);
                    ffStrbufInitS(&block->monitorName, monitor.chars);
                    ffStrbufInitS(&block->path, wallpaperPath.chars);
                    ffStrbufInit(&block->name);
                }
                ffStrbufClear(&monitor);
                ffStrbufClear(&wallpaperPath);
                inBlock = false;
                continue;
            }

            char* eq = strchr(line, '=');
            if (!eq) {
                continue;
            }
            *eq = '\0';
            char* key = trimInPlace(line);
            char* value = normalizeConfigValue(eq + 1);

            if (ffStrEquals(key, "monitor")) {
                ffStrbufSetS(&monitor, value);
            } else if (ffStrEquals(key, "path")) {
                ffStrbufSetS(&wallpaperPath, value);
            }
            continue;
        }

        if (ffStrStartsWith(line, "wallpaper")) {
            char* rest = line + strlen("wallpaper");
            if (*rest == ' ' || *rest == '\t' || *rest == '{') {
                while (*rest == ' ' || *rest == '\t') {
                    ++rest;
                }
                if (*rest == '{') {
                    inBlock = true;
                    ffStrbufClear(&monitor);
                    ffStrbufClear(&wallpaperPath);
                    continue;
                }
            }
        }

        char* eq = strchr(line, '=');
        if (!eq) {
            continue;
        }
        *eq = '\0';
        char* key = trimInPlace(line);
        char* value = normalizeConfigValue(eq + 1);

        if (ffStrEquals(key, "source") && *value) {
            FF_STRBUF_AUTO_DESTROY includePath = ffStrbufCreate();
            if (!expandTilde(value, &includePath) || includePath.length == 0) {
                continue;
            }
            if (!ffIsAbsolutePath(includePath.chars)) {
                const char* slash = strrchr(configPath, '/');
                if (slash) {
                    FF_STRBUF_AUTO_DESTROY relative = ffStrbufCreate();
                    ffStrbufAppendNS(&relative, (uint32_t) (slash - configPath + 1), configPath);
                    ffStrbufAppend(&relative, &includePath);
                    ffStrbufSet(&includePath, &relative);
                }
            }

    #if FF_HAVE_GLOB
            if (strpbrk(includePath.chars, "*?[") != nullptr) {
                glob_t matches;
                if (glob(includePath.chars, GLOB_NOSORT, nullptr, &matches) == 0) {
                    for (size_t i = 0; i < matches.gl_pathc; ++i) {
                        struct stat st;
                        if (stat(matches.gl_pathv[i], &st) == 0 && S_ISREG(st.st_mode)) {
                            parseHyprpaperConfigFile(matches.gl_pathv[i], blocks, depth + 1);
                        }
                    }
                    globfree(&matches);
                }
            } else
    #endif
            {
                parseHyprpaperConfigFile(includePath.chars, blocks, depth + 1);
            }
        }
    }
}

static bool findHyprpaperConfigPath(FFstrbuf* result) {
    FF_STRBUF_AUTO_DESTROY candidate = ffStrbufCreate();

    const char* configHome = getenv("XDG_CONFIG_HOME");
    if (ffStrSet(configHome) && ffIsAbsolutePath(configHome)) {
        ffStrbufSetF(&candidate, "%s/hypr/hyprpaper.conf", configHome);
        if (ffPathExists(candidate.chars, FF_PATHTYPE_FILE)) {
            ffStrbufSet(result, &candidate);
            return true;
        }
    }

    ffStrbufSet(&candidate, &instance.state.platform.homeDir);
    ffStrbufAppendS(&candidate, ".config/hypr/hyprpaper.conf");
    if (ffPathExists(candidate.chars, FF_PATHTYPE_FILE)) {
        ffStrbufSet(result, &candidate);
        return true;
    }

    const char* configDirs = getenv("XDG_CONFIG_DIRS");
    if (ffStrSet(configDirs)) {
        const char* cursor = configDirs;
        while (*cursor) {
            const char* colon = strchr(cursor, ':');
            size_t dirLen = colon ? (size_t) (colon - cursor) : strlen(cursor);
            if (dirLen && ffIsAbsolutePath(cursor)) {
                ffStrbufSetNS(&candidate, (uint32_t) dirLen, cursor);
                ffStrbufAppendS(&candidate, "/hypr/hyprpaper.conf");
                if (ffPathExists(candidate.chars, FF_PATHTYPE_FILE)) {
                    ffStrbufSet(result, &candidate);
                    return true;
                }
            }
            if (!colon) {
                break;
            }
            cursor = colon + 1;
        }
    }

    if (ffPathExists("/etc/xdg/hypr/hyprpaper.conf", FF_PATHTYPE_FILE)) {
        ffStrbufSetS(result, "/etc/xdg/hypr/hyprpaper.conf");
        return true;
    }

    return false;
}

static const FFWallpaperResult* findHyprpaperBlock(const FFlist* blocks, const FFstrbuf* monitorName) {
    const FFWallpaperResult* fallback = nullptr;
    for (uint32_t i = blocks->length; i > 0; --i) {
        const FFWallpaperResult* block = FF_LIST_GET(FFWallpaperResult, *blocks, i - 1);
        if (block->monitorName.length == 0 || ffStrbufEqualS(&block->monitorName, "*")) {
            if (!fallback) {
                fallback = block;
            }
        } else if (ffStrbufEqual(&block->monitorName, monitorName)) {
            return block;
        }
    }
    return fallback;
}

static const char* detectHyprpaperConfig(const FFDisplayServerResult* wm, FFlist* results) {
    FF_STRBUF_AUTO_DESTROY configPath = ffStrbufCreate();
    if (!findHyprpaperConfigPath(&configPath)) {
        return "hyprpaper config file not found";
    }

    FF_LIST_AUTO_DESTROY blocks = ffListCreate();
    parseHyprpaperConfigFile(configPath.chars, &blocks, 0);

    uint32_t before = results->length;
    FF_STRBUF_AUTO_DESTROY resolved = ffStrbufCreate();

    if (wm->displays.length) {
        FF_LIST_FOR_EACH (FFDisplayResult, display, wm->displays) {
            const FFWallpaperResult* block = findHyprpaperBlock(&blocks, &display->name);
            if (block && resolveExistingWallpaperFile(block->path.chars, &resolved)) {
                addWallpaperResult(results, display->name.chars, resolved.chars);
            }
            ffStrbufClear(&resolved);
        }
    } else {
        // No display list available: report configured blocks as-is, last one per monitor wins.
        for (uint32_t i = blocks.length; i > 0; --i) {
            const FFWallpaperResult* block = FF_LIST_GET(FFWallpaperResult, blocks, i - 1);
            if (!resolveExistingWallpaperFile(block->path.chars, &resolved)) {
                continue;
            }
            bool duplicate = false;
            for (uint32_t j = before; j < results->length; ++j) {
                const FFWallpaperResult* added = FF_LIST_GET(FFWallpaperResult, *results, j);
                if (ffStrbufEqual(&added->monitorName, &block->monitorName)) {
                    duplicate = true;
                    break;
                }
            }
            if (!duplicate) {
                addWallpaperResult(results, block->monitorName.chars, resolved.chars);
            }
            ffStrbufClear(&resolved);
        }
    }

    ffWallpaperDestroyResults(&blocks);
    return results->length > before ? nullptr : "No valid wallpaper image found in hyprpaper config";
}

static void parseHyprpaperIpcOutput(FFstrbuf* output, FFlist* results) {
    char* line = output->chars;
    while (line && *line) {
        char* end = strchr(line, '\n');
        if (end) {
            *end = '\0';
        }

        size_t len = strlen(line);
        while (len && (line[len - 1] == '\r' || line[len - 1] == ' ' || line[len - 1] == '\t')) {
            line[--len] = '\0';
        }

        char* separator = strstr(line, ": ");
        if (separator) {
            *separator = '\0';
            char* monitor = trimInPlace(line);
            char* path = separator + 2;
            while (*path == ' ' || *path == '\t') {
                ++path;
            }
            if (*monitor && *path) {
                addWallpaperResultWithPath(results, monitor, path);
            }
        }

        line = end ? end + 1 : nullptr;
    }
}

static const char* detectHyprpaper(const FFDisplayServerResult* wm, FFlist* results) {
    uint32_t before = results->length;
    const char* runtimeDir = getenv("XDG_RUNTIME_DIR");
    const char* instanceSignature = getenv("HYPRLAND_INSTANCE_SIGNATURE");

    if (ffStrSet(runtimeDir) && ffStrSet(instanceSignature)) {
        FF_STRBUF_AUTO_DESTROY socketPath = ffStrbufCreateF("%s/hypr/%s/.hyprpaper.sock", runtimeDir, instanceSignature);
        if (ffPathExists(socketPath.chars, FF_PATHTYPE_ANY)) {
            FF_STRBUF_AUTO_DESTROY exe = ffStrbufCreate();
            if (ffFindExecutableInPath("hyprctl", &exe) == nullptr) {
                FF_STRBUF_AUTO_DESTROY output = ffStrbufCreate();
                if (ffProcessAppendStdOut(&output, (char* const[]){ exe.chars, "hyprpaper", "listactive", nullptr }) == nullptr && output.length) {
                    parseHyprpaperIpcOutput(&output, results);
                    if (results->length > before) {
                        return nullptr;
                    }
                }
            }
        }
    }

    return detectHyprpaperConfig(wm, results);
}

typedef struct SwaybgBlock {
    FFstrbuf output;
    FFstrbuf image;
    uint8_t mode; // 0: default, 1: image mode, 2: solid_color
} SwaybgBlock;

static void swaybgBlockFlush(FFlist* blocks, const FFstrbuf* output, const FFstrbuf* image, uint8_t mode) {
    FF_LIST_FOR_EACH (SwaybgBlock, block, *blocks) {
        if (ffStrbufEqual(&block->output, output)) {
            if (image->length) {
                ffStrbufSet(&block->image, image);
            }
            if (mode != 0) {
                block->mode = mode;
            }
            return;
        }
    }

    SwaybgBlock* block = FF_LIST_ADD(SwaybgBlock, *blocks);
    ffStrbufInitCopy(&block->output, output);
    ffStrbufInit(&block->image);
    ffStrbufAppend(&block->image, image);
    block->mode = mode;
}

static void destroySwaybgBlocks(FFlist* blocks) {
    FF_LIST_FOR_EACH (SwaybgBlock, block, *blocks) {
        ffStrbufDestroy(&block->output);
        ffStrbufDestroy(&block->image);
    }
}

static bool swaybgLongOptionMatches(const char* arg, const char* name) {
    if (!ffStrStartsWith(arg, name)) {
        return false;
    }
    size_t nameLen = strlen(name);
    return arg[nameLen] == '\0' || arg[nameLen] == '=';
}

static void parseSwaybgArgs(uint32_t argc, char** argv, FFlist* blocks) {
    FF_STRBUF_AUTO_DESTROY curOutput = ffStrbufCreateS("*");
    FF_STRBUF_AUTO_DESTROY curImage = ffStrbufCreate();
    uint8_t curMode = 0;

    for (uint32_t i = 1; i < argc; ++i) {
        const char* arg = argv[i];
        if (arg[0] != '-' || arg[1] == '\0') {
            continue;
        }

        char option = '\0';
        const char* value = nullptr;

        if (arg[1] == '-') {
            if (arg[2] == '\0') {
                break;
            }
            const char* body = arg + 2;
            const char* eq = strchr(body, '=');

            if (swaybgLongOptionMatches(body, "image")) {
                option = 'i';
            } else if (swaybgLongOptionMatches(body, "mode")) {
                option = 'm';
            } else if (swaybgLongOptionMatches(body, "output")) {
                option = 'o';
            } else if (swaybgLongOptionMatches(body, "color")) {
                option = 'c';
            } else if (swaybgLongOptionMatches(body, "help")) {
                return;
            } else if (swaybgLongOptionMatches(body, "version")) {
                return;
            } else {
                continue;
            }

            if (eq) {
                value = eq + 1;
            } else {
                if (i + 1 >= argc) {
                    break;
                }
                value = argv[++i];
            }
        } else {
            option = arg[1];
            if (arg[2] != '\0') {
                value = arg + 2;
            } else if (option == 'i' || option == 'm' || option == 'o' || option == 'c') {
                if (i + 1 >= argc) {
                    break;
                }
                value = argv[++i];
            }
        }

        switch (option) {
            case 'o':
                if (!value) {
                    break;
                }
                swaybgBlockFlush(blocks, &curOutput, &curImage, curMode);
                ffStrbufSetS(&curOutput, value);
                ffStrbufClear(&curImage);
                curMode = 0;
                break;
            case 'i':
                if (!value) {
                    break;
                }
                ffStrbufSetS(&curImage, value);
                break;
            case 'm':
                if (!value) {
                    break;
                }
                if (ffStrEquals(value, "solid_color")) {
                    curMode = 2;
                } else if (ffStrEquals(value, "stretch") || ffStrEquals(value, "fill") || ffStrEquals(value, "fit") || ffStrEquals(value, "center") || ffStrEquals(value, "tile")) {
                    curMode = 1;
                } else {
                    curMode = 0; // swaybg falls back to the default mode for invalid values
                }
                break;
            case 'h':
            case 'v':
                return;
            case 'c':
                break; // colors are not wallpapers
            default:
                break;
        }
    }

    swaybgBlockFlush(blocks, &curOutput, &curImage, curMode);
}

static void resolveSwaybgImagePath(const char* path, const FFstrbuf* cwd, FFstrbuf* out) {
    ffStrbufClear(out);
    if (ffIsAbsolutePath(path)) {
        ffStrbufSetS(out, path);
        return;
    }
    if (cwd && cwd->length) {
        ffStrbufAppend(out, cwd);
        ffStrbufAppendC(out, '/');
    }
    ffStrbufAppendS(out, path);

    char* resolved = realpath(out->chars, nullptr);
    if (resolved) {
        ffStrbufSetS(out, resolved);
        free(resolved);
    }
}

static void swaybgBlocksToResults(const FFlist* blocks, const FFDisplayServerResult* wm, const FFstrbuf* cwd, FFlist* results) {
    FF_STRBUF_AUTO_DESTROY resolved = ffStrbufCreate();

    if (wm->displays.length) {
        FF_LIST_FOR_EACH (FFDisplayResult, display, wm->displays) {
            const SwaybgBlock* specific = nullptr;
            const SwaybgBlock* fallback = nullptr;
            FF_LIST_FOR_EACH (SwaybgBlock, block, *blocks) {
                if (ffStrbufEqual(&block->output, &display->name)) {
                    specific = block;
                } else if (ffStrbufEqualS(&block->output, "*")) {
                    fallback = block;
                }
            }

            const SwaybgBlock* chosen = specific ? specific : fallback;
            if (!chosen || !chosen->image.length || chosen->mode == 2) {
                continue;
            }
            resolveSwaybgImagePath(chosen->image.chars, cwd, &resolved);
            addWallpaperResult(results, display->name.chars, resolved.chars);
        }
        return;
    }

    FF_LIST_FOR_EACH (SwaybgBlock, block, *blocks) {
        if (!block->image.length || block->mode == 2) {
            continue;
        }
        resolveSwaybgImagePath(block->image.chars, cwd, &resolved);
        addWallpaperResult(results, ffStrbufEqualS(&block->output, "*") ? "" : block->output.chars, resolved.chars);
    }
}

static const char* detectSwaybg(const FFDisplayServerResult* wm, FFlist* results) {
    DIR* proc = opendir("/proc");
    if (!proc) {
        return "Failed to open /proc";
    }

    FF_LIST_AUTO_DESTROY best = ffListCreate();

    FF_STRBUF_AUTO_DESTROY pathBuf = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY comm = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY cmdline = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY cwd = ffStrbufCreate();
    struct dirent* entry;

    while ((entry = readdir(proc)) != nullptr) {
        bool isPid = true;
        for (const char* p = entry->d_name; *p; ++p) {
            if (!ffCharIsDigit(*p)) {
                isPid = false;
                break;
            }
        }
        if (!isPid) {
            continue;
        }

        ffStrbufSetF(&pathBuf, "/proc/%s/comm", entry->d_name);
        if (!ffReadFileBuffer(pathBuf.chars, &comm)) {
            continue;
        }
        ffStrbufTrimRightSpace(&comm);
        if (!ffStrbufEqualS(&comm, "swaybg")) {
            continue;
        }

        ffStrbufSetF(&pathBuf, "/proc/%s", entry->d_name);
        struct stat st;
        if (stat(pathBuf.chars, &st) != 0 || st.st_uid != getuid()) {
            continue;
        }

        ffStrbufSetF(&pathBuf, "/proc/%s/cmdline", entry->d_name);
        if (!ffReadFileBuffer(pathBuf.chars, &cmdline) || cmdline.length == 0) {
            continue;
        }

        ffStrbufSetF(&pathBuf, "/proc/%s/cwd", entry->d_name);
        char cwdBuffer[4096];
        ssize_t cwdLength = readlink(pathBuf.chars, cwdBuffer, sizeof(cwdBuffer) - 1);
        if (cwdLength > 0) {
            cwdBuffer[cwdLength] = '\0';
            ffStrbufSetS(&cwd, cwdBuffer);
        } else {
            ffStrbufClear(&cwd);
        }

        char* argv[256];
        uint32_t argc = 0;
        uint32_t position = 0;
        while (position < cmdline.length && argc < 256) {
            argv[argc++] = cmdline.chars + position;
            position += (uint32_t) strlen(cmdline.chars + position) + 1;
        }

        FF_LIST_AUTO_DESTROY blocks = ffListCreate();
        parseSwaybgArgs(argc, argv, &blocks);

        FF_LIST_AUTO_DESTROY candidate = ffListCreate();
        swaybgBlocksToResults(&blocks, wm, &cwd, &candidate);
        destroySwaybgBlocks(&blocks);

        if (candidate.length > best.length) {
            ffWallpaperDestroyResults(&best);
            best.length = 0;
            FF_LIST_FOR_EACH (FFWallpaperResult, result, candidate) {
                addWallpaperResult(&best, result->monitorName.chars, result->path.chars);
            }
        }
        ffWallpaperDestroyResults(&candidate);
    }

    closedir(proc);

    if (best.length == 0) {
        return "No running swaybg process with an image wallpaper";
    }

    FF_LIST_FOR_EACH (FFWallpaperResult, result, best) {
        addWallpaperResult(results, result->monitorName.chars, result->path.chars);
    }
    ffWallpaperDestroyResults(&best);
    return nullptr;
}

typedef struct XfceBackdrop {
    FFstrbuf monitor;
    FFstrbuf path;
    uint32_t workspace;
} XfceBackdrop;

typedef struct XfceBackdropCtx {
    FFlist* backdrops;
} XfceBackdropCtx;

static void setXfceBackdropPath(FFstrbuf* path, const char* value) {
    if (ffStrStartsWith(value, "file://")) {
        ffStrbufSetS(path, value + strlen("file://"));
    } else {
        ffStrbufSetS(path, value);
    }
}

static bool xfceBackdropCallback(void* data, const char* key, const char* value) {
    const char prefix[] = "/backdrop/screen0/monitor";
    const char workspacePrefix[] = "/workspace";
    const char suffix[] = "/last-image";
    if (!ffStrStartsWith(key, prefix) || !*value) {
        return true;
    }

    const char* monStart = key + sizeof(prefix) - 1;
    const char* ws = strstr(monStart, workspacePrefix);
    if (!ws || ws == monStart || !ffStrEndsWith(ws, suffix)) {
        return true;
    }

    const char* wsDigits = ws + sizeof(workspacePrefix) - 1;
    const char* wsEnd = ws + strlen(ws) - sizeof(suffix) + 1;
    if (wsDigits >= wsEnd) {
        return true;
    }
    char* parseEnd = nullptr;
    unsigned long workspace = strtoul(wsDigits, &parseEnd, 10);
    if (parseEnd != wsEnd || workspace > UINT32_MAX) {
        return true;
    }

    uint32_t monLen = (uint32_t) (ws - monStart);
    XfceBackdropCtx* ctx = (XfceBackdropCtx*) data;
    FF_LIST_FOR_EACH (XfceBackdrop, backdrop, *ctx->backdrops) {
        if (ffStrbufEqualNS(&backdrop->monitor, monLen, monStart)) {
            // workspace0 is the default; prefer the lowest workspace index when several exist
            if (backdrop->workspace > (uint32_t) workspace) {
                backdrop->workspace = (uint32_t) workspace;
                setXfceBackdropPath(&backdrop->path, value);
            }
            return true;
        }
    }

    XfceBackdrop* backdrop = FF_LIST_ADD(XfceBackdrop, *ctx->backdrops);
    ffStrbufInitNS(&backdrop->monitor, monLen, monStart);
    ffStrbufInit(&backdrop->path);
    setXfceBackdropPath(&backdrop->path, value);
    backdrop->workspace = (uint32_t) workspace;
    return true;
}

static void destroyXfceBackdrops(FFlist* backdrops) {
    FF_LIST_FOR_EACH (XfceBackdrop, backdrop, *backdrops) {
        ffStrbufDestroy(&backdrop->monitor);
        ffStrbufDestroy(&backdrop->path);
    }
}

static bool xfceMonitorIsIndex(const FFstrbuf* monitor, uint32_t* out) {
    if (monitor->length == 0) {
        return false;
    }
    for (uint32_t i = 0; i < monitor->length; ++i) {
        if (!ffCharIsDigit(monitor->chars[i])) {
            return false;
        }
    }
    *out = (uint32_t) strtoul(monitor->chars, nullptr, 10);
    return true;
}

static const XfceBackdrop* findXfceBackdrop(const FFlist* backdrops, const FFDisplayResult* display, uint32_t displayIndex) {
    const XfceBackdrop* numeric = nullptr;
    FF_LIST_FOR_EACH (XfceBackdrop, backdrop, *backdrops) {
        if (ffStrbufEqual(&backdrop->monitor, &display->name)) {
            return backdrop;
        }
        uint32_t index;
        if (xfceMonitorIsIndex(&backdrop->monitor, &index) && index == displayIndex) {
            numeric = backdrop;
        }
    }
    if (numeric) {
        return numeric;
    }
    FF_LIST_FOR_EACH (XfceBackdrop, backdrop, *backdrops) {
        if (ffStrbufIgnCaseEqual(&backdrop->monitor, &display->name)) {
            return backdrop;
        }
    }
    return nullptr;
}

static const char* detectXfce(const FFDisplayServerResult* wm, FFlist* results) {
    FF_LIST_AUTO_DESTROY backdrops = ffListCreate();
    XfceBackdropCtx ctx = { .backdrops = &backdrops };
    ffSettingsGetXFConfProperties("xfce4-desktop", "/backdrop/screen0", xfceBackdropCallback, &ctx);
    if (backdrops.length == 0) {
        return "Failed to detect wallpaper from xfconf";
    }

    uint32_t before = results->length;
    if (wm->displays.length) {
        uint32_t index = 0;
        FF_LIST_FOR_EACH (FFDisplayResult, display, wm->displays) {
            const XfceBackdrop* backdrop = findXfceBackdrop(&backdrops, display, index);
            if (backdrop) {
                addWallpaperResult(results, display->name.chars, backdrop->path.chars);
            }
            ++index;
        }
    } else {
        FF_LIST_FOR_EACH (XfceBackdrop, backdrop, backdrops) {
            addWallpaperResult(results, backdrop->monitor.chars, backdrop->path.chars);
        }
    }
    destroyXfceBackdrops(&backdrops);
    return results->length > before ? nullptr : "Failed to match xfconf wallpapers to displays";
}

typedef struct PlasmaContainment {
    FFstrbuf id;
    FFstrbuf activityId;
    FFstrbuf image;
    int32_t lastScreen;
} PlasmaContainment;

static void destroyPlasmaContainments(FFlist* containments) {
    FF_LIST_FOR_EACH (PlasmaContainment, containment, *containments) {
        ffStrbufDestroy(&containment->id);
        ffStrbufDestroy(&containment->activityId);
        ffStrbufDestroy(&containment->image);
    }
}

static PlasmaContainment* findPlasmaContainment(FFlist* containments, const char* id, uint32_t idLen) {
    FF_LIST_FOR_EACH (PlasmaContainment, containment, *containments) {
        if (ffStrbufEqualNS(&containment->id, idLen, id)) {
            return containment;
        }
    }

    PlasmaContainment* containment = FF_LIST_ADD(PlasmaContainment, *containments);
    ffStrbufInitNS(&containment->id, idLen, id);
    ffStrbufInit(&containment->activityId);
    ffStrbufInit(&containment->image);
    containment->lastScreen = -1;
    return containment;
}

static void parsePlasmaAppletsrc(const char* filename, FFlist* containments) {
    FF_STRBUF_AUTO_DESTROY content = ffStrbufCreate();
    if (!ffReadFileBuffer(filename, &content)) {
        return;
    }

    PlasmaContainment* current = nullptr;
    bool inImageSection = false;
    const char containmentPrefix[] = "[Containments][";
    const char generalSuffix[] = "[General]";

    char* cursor = content.chars;
    while (*cursor) {
        char* line = cursor;
        char* newline = strchr(cursor, '\n');
        if (newline) {
            *newline = '\0';
            cursor = newline + 1;
        } else {
            cursor = line + strlen(line);
        }

        size_t len = strlen(line);
        while (len && (line[len - 1] == '\r' || line[len - 1] == ' ' || line[len - 1] == '\t')) {
            line[--len] = '\0';
        }

        if (line[0] != '[') {
            if (current) {
                if (inImageSection) {
                    if (ffStrStartsWith(line, "Image=")) {
                        const char* value = line + strlen("Image=");
                        if (ffStrStartsWith(value, "file://")) {
                            value += strlen("file://");
                        }
                        ffStrbufSetS(&current->image, value);
                    }
                } else if (ffStrStartsWith(line, "lastScreen=")) {
                    const char* value = line + strlen("lastScreen=");
                    char* parseEnd = nullptr;
                    long screen = strtol(value, &parseEnd, 10);
                    if (parseEnd != value && screen >= 0 && screen <= INT32_MAX) {
                        current->lastScreen = (int32_t) screen;
                    }
                } else if (ffStrStartsWith(line, "activityId=")) {
                    ffStrbufSetS(&current->activityId, line + strlen("activityId="));
                }
            }
            continue;
        }

        current = nullptr;
        inImageSection = false;
        if (!ffStrStartsWith(line, containmentPrefix)) {
            continue;
        }

        const char* idStart = line + sizeof(containmentPrefix) - 1;
        const char* idEnd = strchr(idStart, ']');
        if (!idEnd || idEnd == idStart) {
            continue;
        }
        uint32_t idLen = (uint32_t) (idEnd - idStart);
        const char* rest = idEnd + 1;
        if (*rest == '\0') {
            current = findPlasmaContainment(containments, idStart, idLen);
        } else if (ffStrStartsWith(rest, "[Wallpaper]")) {
            const char* general = strstr(rest, generalSuffix);
            if (general && general[sizeof(generalSuffix) - 1] == '\0') {
                current = findPlasmaContainment(containments, idStart, idLen);
                inImageSection = true;
            }
        }
    }
}

static const char* detectPlasma(const FFDisplayServerResult* wm, FFlist* results) {
    FF_LIST_AUTO_DESTROY containments = ffListCreate();
    FF_STRBUF_AUTO_DESTROY currentActivity = ffStrbufCreate();
    ffSettingsGetPlasmaCurrentActivity(&currentActivity);

    FF_LIST_FOR_EACH (FFstrbuf, configDir, instance.state.platform.configDirs) {
        FF_STRBUF_AUTO_DESTROY path = ffStrbufCreateCopy(configDir);
        ffStrbufAppendS(&path, "plasma-org.kde.plasma.desktop-appletsrc");
        parsePlasmaAppletsrc(path.chars, &containments);
    }
    if (containments.length == 0) {
        return "Failed to detect wallpaper from Plasma config";
    }

    uint32_t before = results->length;
    uint32_t screenCount = wm->displays.length ? wm->displays.length : 1;
    for (uint32_t screen = 0; screen < screenCount; ++screen) {
        const PlasmaContainment* chosen = nullptr;
        bool chosenActivityMatch = false;
        FF_LIST_FOR_EACH (PlasmaContainment, containment, containments) {
            if (!containment->image.length || containment->lastScreen != (int32_t) screen) {
                continue;
            }
            bool activityMatch = currentActivity.length == 0 || containment->activityId.length == 0 ||
                ffStrbufEqual(&containment->activityId, &currentActivity);
            if (chosenActivityMatch && !activityMatch) {
                continue;
            }
            if (activityMatch && !chosenActivityMatch) {
                chosenActivityMatch = true;
            } else if (activityMatch != chosenActivityMatch) {
                continue;
            }
            chosen = containment;
        }
        if (!chosen) {
            continue;
        }
        const char* name = screen < wm->displays.length
            ? FF_LIST_GET(FFDisplayResult, wm->displays, screen)->name.chars
            : "";
        addWallpaperResult(results, name, chosen->image.chars);
    }
    destroyPlasmaContainments(&containments);
    return results->length > before ? nullptr : "Failed to match Plasma wallpapers to displays";
}
#endif

static const char* detectCosmicComp(const FFDisplayServerResult* wm, FFlist* results) {
    uint32_t before = results->length;
    FF_STRBUF_AUTO_DESTROY basePath = ffStrbufCreateCopy(FF_LIST_FIRST(FFstrbuf, instance.state.platform.configDirs));
    ffStrbufAppendS(&basePath, "cosmic/com.system76.CosmicBackground/v1/");
    uint32_t baseLength = basePath.length;

    FF_STRBUF_AUTO_DESTROY backgrounds = ffStrbufCreate();
    ffStrbufAppendS(&basePath, "backgrounds");
    if (ffReadFileBuffer(basePath.chars, &backgrounds)) {
        // backgrounds is a list of monitor names; each has an `output.<monitor>` file.
        const char* cursor = backgrounds.chars;
        while ((cursor = strchr(cursor, '"')) != nullptr) {
            const char* nameStart = cursor + 1;
            const char* nameEnd = strchr(nameStart, '"');
            if (!nameEnd) {
                break;
            }
            cursor = nameEnd + 1;
            if (nameEnd == nameStart) {
                continue;
            }

            FF_STRBUF_AUTO_DESTROY monitor = ffStrbufCreate();
            ffStrbufAppendNS(&monitor, (uint32_t) (nameEnd - nameStart), nameStart);

            ffStrbufSubstrBefore(&basePath, baseLength);
            ffStrbufAppendS(&basePath, "output.");
            ffStrbufAppend(&basePath, &monitor);

            FF_STRBUF_AUTO_DESTROY output = ffStrbufCreate();
            if (!ffReadFileBuffer(basePath.chars, &output)) {
                continue;
            }

            const char* sourceStart = strstr(output.chars, "source:");
            if (sourceStart == nullptr) {
                continue;
            }
            const char* pathStart = strstr(sourceStart, "Path(");
            if (pathStart == nullptr) {
                continue;
            }
            pathStart += strlen("Path(");
            while (*pathStart == ' ' || *pathStart == '\t') {
                ++pathStart;
            }
            if (*pathStart != '\'' && *pathStart != '"') {
                continue;
            }

            char quote = *pathStart;
            ++pathStart;
            const char* pathEnd = strchr(pathStart, quote);
            if (pathEnd == nullptr || pathEnd == pathStart) {
                continue;
            }

            FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
            ffStrbufAppendNS(&path, (uint32_t) (pathEnd - pathStart), pathStart);
            addWallpaperResult(results, monitor.chars, path.chars);
        }

        if (results->length > before) {
            return nullptr;
        }
    }

    ffStrbufSubstrBefore(&basePath, baseLength);
    ffStrbufAppendS(&basePath, "all");
    FF_STRBUF_AUTO_DESTROY all = ffStrbufCreate();
    if (!ffReadFileBuffer(basePath.chars, &all)) {
        FF_DEBUG("Failed to read \"%s\"", basePath.chars);
        return "Failed to read COSMIC wallpaper config";
    }

    const char* sourceStart = strstr(all.chars, "source:");
    if (sourceStart == nullptr) {
        FF_DEBUG("The COSMIC wallpaper config does not contain \"source:\"");
        return "COSMIC wallpaper config doesn't contain source";
    }
    const char* pathStart = strstr(sourceStart, "Path(");
    if (pathStart == nullptr) {
        FF_DEBUG("The COSMIC wallpaper source does not contain \"Path(\"");
        return "COSMIC wallpaper source is not a Path value";
    }
    pathStart += strlen("Path(");
    while (*pathStart == ' ' || *pathStart == '\t') {
        ++pathStart;
    }
    if (*pathStart != '\'' && *pathStart != '"') {
        FF_DEBUG("The COSMIC wallpaper Path does not start with a quote");
        return "COSMIC wallpaper Path format is invalid";
    }
    char quote = *pathStart;
    ++pathStart;
    const char* pathEnd = strchr(pathStart, quote);
    if (pathEnd == nullptr || pathEnd == pathStart) {
        FF_DEBUG("The COSMIC wallpaper path is empty");
        return "COSMIC wallpaper path is empty";
    }

    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    ffStrbufAppendNS(&path, (uint32_t) (pathEnd - pathStart), pathStart);
    addResultForAllDisplays(results, wm, path.chars);
    return nullptr;
}

// Android compiles this file next to wallpaper_android.c, which owns ffDetectWallpaper and calls
// this one only while the display server is not SurfaceFlinger -- so the entry point has to step
// aside there. Same arrangement as terminalfont_linux.c and terminalfont_android.c.
const char*
#ifdef __ANDROID__
ffDetectWallpaperLinux
#else
ffDetectWallpaper
#endif
    (FFlist* results) {
    const FFDisplayServerResult* wm = ffConnectDisplayServer();
    if (ffStrbufIgnCaseEqualS(&wm->wmPrettyName, FF_WM_PRETTY_COSMIC_COMP)) {
        return detectCosmicComp(wm, results);
    }

#ifndef __ANDROID__
    if (detectAwww(results) == nullptr) {
        return nullptr;
    }

    if (detectHyprpaper(wm, results) == nullptr) {
        return nullptr;
    }

    if (detectSwaybg(wm, results) == nullptr) {
        return nullptr;
    }

    if (ffStrbufIgnCaseEqualS(&wm->dePrettyName, FF_DE_PRETTY_XFCE4)) {
        return detectXfce(wm, results);
    }

    if (ffStrbufIgnCaseEqualS(&wm->dePrettyName, FF_DE_PRETTY_PLASMA)) {
        return detectPlasma(wm, results);
    }
#endif

    const FFstrbuf* wallpaper = nullptr;
    const FFGTKResult* gtk = ffDetectGTK4();
    if (gtk->wallpaper.length) {
        wallpaper = &gtk->wallpaper;
    } else {
        const FFQtResult* qt = ffDetectQt();
        if (qt->wallpaper.length) {
            wallpaper = &qt->wallpaper;
        }
    }

    if (!wallpaper) {
        FF_DEBUG("Neither GTK nor Qt reported a wallpaper path");
        return "Failed to detect the current wallpaper path";
    }

    if (ffStrbufStartsWithS(wallpaper, "file:///")) {
        addResultForAllDisplays(results, wm, wallpaper->chars + strlen("file://"));
    } else {
        addResultForAllDisplays(results, wm, wallpaper->chars);
    }
    return nullptr;
}
