#include "terminalfont.h"
#include "common/io.h"
#include "common/properties.h"
#include "common/processing.h"
#include "common/debug.h"
#include "common/strutil.h"
#include "detection/terminalshell/terminalshell.h"

#if __APPLE__
    #include <TargetConditionals.h>
    #include "common/apple/cf_helpers.h"
#endif

// `prefix` is the table of the font options, `normal` is the table in it for the normal font.
// If `commonFamily` is set, it receives the `family` of the `prefix` table itself.
static void parseTomlFontConfig(FFstrbuf* config, const char* prefix, const char* normal, FFstrbuf* fontFamily, FFstrbuf* fontStyle, FFstrbuf* fontSize, FFstrbuf* commonFamily) {
    const uint32_t prefixLength = (uint32_t) strlen(prefix);
    const uint32_t normalLength = (uint32_t) strlen(normal);
    FF_STRBUF_AUTO_DESTROY table = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY key = ffStrbufCreate();

    char* rawLine = nullptr;
    size_t len = 0;
    while (ffStrbufGetline(&rawLine, &len, config)) {
        const char* line = rawLine + strspn(rawLine, " \t");

        if (*line == '[') {
            // [font.normal]
            ffStrbufClear(&table);
            ffStrbufAppendSUntilC(&table, line + 1, ']');
            ffStrbufAppendC(&table, '.');
            continue;
        }

        const char* value = strchr(line, '=');
        if (*line == '#' || !value) {
            continue;
        }

        // `normal.family` in `[font]` is the same as `family` in `[font.normal]`
        ffStrbufSet(&key, &table);
        ffStrbufAppendNS(&key, (uint32_t) (value - line), line);
        ffStrbufRemoveStrings(&key, 2, (const char*[]) { " ", "\t" });
        ++value;

        if (!ffStrbufStartsWithS(&key, prefix)) {
            continue;
        }
        const char* option = key.chars + prefixLength;
        const char* normalOption = ffStrStartsWith(option, normal) ? option + normalLength : nullptr;

        if (ffStrEquals(option, "size")) {
            ffStrbufClear(fontSize);
            ffParsePropLine(value, "", fontSize);
            ffStrbufSubstrBeforeFirstC(fontSize, '#'); // Trailing comment
            ffStrbufTrimRightSpace(fontSize);
        } else if (commonFamily && ffStrEquals(option, "family")) {
            ffStrbufClear(commonFamily);
            ffParsePropLine(value, "", commonFamily);
        } else if (!normalOption) {
            continue;
        } else if (ffStrEquals(normalOption, ".family")) {
            ffStrbufClear(fontFamily);
            ffParsePropLine(value, "", fontFamily);
        } else if (ffStrEquals(normalOption, ".style")) {
            ffStrbufClear(fontStyle);
            ffParsePropLine(value, "", fontStyle);
        } else if (ffStrEquals(normalOption, "")) {
            // { family = "Fira Code", style = "Medium" }
            FF_STRBUF_AUTO_DESTROY inlineTable = ffStrbufCreateS(value);
            ffStrbufSubstrBeforeFirstC(&inlineTable, '}');
            ffStrbufTrimSpace(&inlineTable);
            ffStrbufTrimLeft(&inlineTable, '{');
            ffStrbufReplaceAllC(&inlineTable, ',', '\n'); // Assume no commas in font names

            ffStrbufClear(fontFamily);
            ffStrbufClear(fontStyle);
            ffParsePropLines(inlineTable.chars, "family =", fontFamily);
            ffParsePropLines(inlineTable.chars, "style =", fontStyle);
        }
    }
}

static void detectAlacritty(FFTerminalFontResult* terminalFont) {
    // Doc: https://alacritty.org/config-alacritty.html#s26
    FF_STRBUF_AUTO_DESTROY fontFamily = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontStyle = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontSize = ffStrbufCreate();

    // Alacritty only reads the first config file it finds, in this order
    const char* paths[] = { "alacritty/alacritty.toml", "alacritty.toml", ".alacritty.toml" };
    for (uint32_t i = 0; i < ARRAY_SIZE(paths); ++i) {
        FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
        FF_STRBUF_AUTO_DESTROY config = ffStrbufCreate();
        if (ffSearchUserConfigFile(&instance.state.platform.configDirs, paths[i], &path) && ffAppendFileBuffer(path.chars, &config)) {
            parseTomlFontConfig(&config, "font.", "normal", &fontFamily, &fontStyle, &fontSize, nullptr);
            break;
        }
    }

    if (fontFamily.length == 0) {
#if __APPLE__
        ffStrbufSetStatic(&fontFamily, "Menlo");
#elif _WIN32
        ffStrbufSetStatic(&fontFamily, "Consolas");
#else
        ffStrbufSetStatic(&fontFamily, "monospace");
#endif
    }
    if (fontStyle.length == 0) {
        ffStrbufSetStatic(&fontStyle, "Regular");
    }

    if (fontSize.length == 0) {
        ffStrbufSetStatic(&fontSize, "11.25");
    }

    ffFontInitMoveValues(&terminalFont->font, &fontFamily, &fontSize, &fontStyle);
}

static void parseGhosttyLines(FFstrbuf* config, const char* path, FFstrbuf* fontName, FFstrbuf* fontNameFallback, FFstrbuf* fontSize, FFlist* configFiles /* list of FFstrbuf */) {
    // Maximum number of `config-file` directives to follow, guarding against runaway includes
    enum { FF_GHOSTTY_MAX_CONFIG_FILES = 16 };

    FF_STRBUF_AUTO_DESTROY temp = ffStrbufCreate();
    char* line = nullptr;
    size_t len = 0;
    while (ffStrbufGetline(&line, &len, config)) {
        if (ffParsePropLine(line, "font-family =", &temp)) {
            FF_DEBUG("found font-family='%s' in %s", temp.chars, path ?: "<lines>");
            // Ghostty appends to a fallback list; the first entry is the primary font.
            // An empty value resets the list.
            if (temp.length == 0) {
                ffStrbufClear(fontName);
                ffStrbufClear(fontNameFallback);
            } else if (fontName->length == 0) {
                ffStrbufSet(fontName, &temp);
            } else if (fontNameFallback->length == 0) {
                ffStrbufSet(fontNameFallback, &temp);
            }
            ffStrbufClear(&temp);
        } else if (ffParsePropLine(line, "font-size =", &temp)) {
            FF_DEBUG("found font-size='%s' in %s", temp.chars, path ?: "<lines>");
            // Latter overrides former
            ffStrbufDestroy(fontSize);
            ffStrbufInitMove(fontSize, &temp);
        } else if (path && ffParsePropLine(line, "config-file =", &temp)) {
            // Doc: https://ghostty.org/docs/config/reference#config-file
            // A leading `?` suppresses errors if the file doesn't exist; missing files are skipped here either way
            ffStrbufTrimLeft(&temp, '?');
            ffStrbufTrim(&temp, '"');
            if (temp.length == 0) {
                continue;
            }

            if (!ffStrbufStartsWithC(&temp, '/')) {
                // Relative paths are relative to the file containing the `config-file` directive
                FF_STRBUF_AUTO_DESTROY absolutePath = ffStrbufCreateS(path);
                ffStrbufSubstrBeforeLastC(&absolutePath, '/');
                ffStrbufAppendC(&absolutePath, '/');
                ffStrbufAppend(&absolutePath, &temp);
                ffStrbufDestroy(&temp);
                ffStrbufInitMove(&temp, &absolutePath);
            }

            // Each unique file is only loaded once, which also prevents include cycles
            bool loaded = ffStrbufEqualS(&temp, path);
            if (!loaded) {
                FF_LIST_FOR_EACH(FFstrbuf, it, *configFiles) {
                    if (ffStrbufEqual(it, &temp)) {
                        loaded = true;
                        break;
                    }
                }
            }

            if (loaded) {
                FF_DEBUG("config-file '%s' was already loaded, skipping to avoid cycles", temp.chars);
            } else if (configFiles->length >= FF_GHOSTTY_MAX_CONFIG_FILES) {
                FF_DEBUG("too many config-file directives, ignoring '%s'", temp.chars);
            } else {
                FF_DEBUG("found config-file='%s' in %s", temp.chars, path);
                ffStrbufInitMove(FF_LIST_ADD(FFstrbuf, *configFiles), &temp);
            }
            ffStrbufClear(&temp);
        }
    }
}

static bool parseGhosttyConfig(FFstrbuf* path, FFstrbuf* fontName, FFstrbuf* fontNameFallback, FFstrbuf* fontSize, FFlist* configFiles /* list of FFstrbuf */) {
    FF_DEBUG("parsing config: %s", path->chars);

    FF_STRBUF_AUTO_DESTROY buffer = ffStrbufCreate();
    if (!ffAppendFileBuffer(path->chars, &buffer)) {
        FF_DEBUG("cannot read config: %s", path->chars);
        if (ffStrbufEndsWithS(path, ".ghostty")) {
            FF_DEBUG("Trying to load config without .ghostty extension");
            path->chars[path->length - strlen(".ghostty")] = '\0';
            bool ok = ffAppendFileBuffer(path->chars, &buffer);
            path->chars[path->length - strlen(".ghostty")] = '.';
            if (!ok) {
                FF_DEBUG("cannot read config: %s", path->chars);
                return false;
            }
        } else {
            return false;
        }
    }

    parseGhosttyLines(&buffer, path->chars, fontName, fontNameFallback, fontSize, configFiles);
    return true;
}

static void detectGhostty(FFTerminalFontResult* terminalFont, [[maybe_unused]] const char* configPathMac, const char* configPathUnix) {
    FF_DEBUG("detectGhostty: start");
    FF_STRBUF_AUTO_DESTROY configPath = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontName = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontNameFallback = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontSize = ffStrbufCreate();
    FF_LIST_AUTO_DESTROY configFiles = ffListCreate(); // list of FFstrbuf

    // Ghostty loads the XDG config first, then (on macOS) the Application Support config,
    // so values in the latter override the former
    if (instance.state.platform.configDirs.length > 0) {
        ffStrbufSet(&configPath, FF_LIST_FIRST(FFstrbuf, instance.state.platform.configDirs));
        ffStrbufAppendS(&configPath, configPathUnix); // ghostty/config
        parseGhosttyConfig(&configPath, &fontName, &fontNameFallback, &fontSize, &configFiles);
    }

#if __APPLE__
    ffStrbufSet(&configPath, &instance.state.platform.homeDir);
    ffStrbufAppendS(&configPath, "Library/Application Support/");
    ffStrbufAppendS(&configPath, configPathMac); // com.mitchellh.ghostty/config
    parseGhosttyConfig(&configPath, &fontName, &fontNameFallback, &fontSize, &configFiles);
#endif

    // Files referenced by `config-file` don't take effect until the whole configuration is loaded,
    // so they are parsed after all root config files, in the order they were found
    for (uint32_t i = 0; i < configFiles.length; ++i) {
        // Copy the path as parseGhosttyConfig may grow the list, invalidating pointers into it
        ffStrbufSet(&configPath, FF_LIST_GET(FFstrbuf, configFiles, i));
        parseGhosttyConfig(&configPath, &fontName, &fontNameFallback, &fontSize, &configFiles);
    }

    FF_LIST_FOR_EACH(FFstrbuf, it, configFiles) {
        ffStrbufDestroy(it);
    }

    if (fontName.length == 0) {
        ffStrbufAppendS(&fontName, "JetBrainsMono Nerd Font");
        FF_DEBUG("using default family='%s'", fontName.chars);
    }

    if (fontSize.length == 0) {
        ffStrbufAppendS(&fontSize,
#if __APPLE__
            "13"
#else
            "12"
#endif
        );
        FF_DEBUG("using default size='%s'", fontSize.chars);
    }

    ffFontInitValues(&terminalFont->font, fontName.chars, fontSize.chars);
    if (fontNameFallback.length > 0) {
        FF_DEBUG("applying fallback family='%s'", fontNameFallback.chars);
        ffFontInitValues(&terminalFont->fallback, fontNameFallback.chars, nullptr);
    }
    FF_DEBUG("result family='%s' size='%s'%s", fontName.chars, fontSize.chars, fontNameFallback.length ? " (with fallback)" : "");
    FF_DEBUG("detectGhostty: end");
}

[[maybe_unused]] static void detectTTY(FFTerminalFontResult* terminalFont) {
    FF_STRBUF_AUTO_DESTROY fontName = ffStrbufCreate();

    ffParsePropFile(FASTFETCH_TARGET_DIR_ETC "/vconsole.conf", "Font =", &fontName);

    if (fontName.length == 0) {
        ffStrbufAppendS(&fontName, "VGA default kernel font ");
        ffProcessAppendStdOut(&fontName, (char* const[]){ "showconsolefont", "--info", nullptr });

        ffStrbufTrimRight(&fontName, ' ');
    }

    if (fontName.length > 0) {
        ffFontInitCopy(&terminalFont->font, fontName.chars);
    } else {
        ffStrbufAppendS(&terminalFont->error, "Couldn't find Font in " FASTFETCH_TARGET_DIR_ETC "/vconsole.conf");
    }
}

[[maybe_unused]] static bool detectKitty(const FFstrbuf* exe, FFTerminalFontResult* result) {
    FF_STRBUF_AUTO_DESTROY fontName = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontSize = ffStrbufCreate();

    char fontHex[512] = "", sizeHex[512] = "";
    // https://github.com/fastfetch-cli/fastfetch/discussions/1030#discussioncomment-9845233
    if (ffGetTerminalResponse(
            "\eP+q6b697474792d71756572792d666f6e745f66616d696c79;6b697474792d71756572792d666f6e745f73697a65\e\\", // kitty-query-font_family;kitty-query-font_size
            2,
            "\eP1+r%*[^=]=%511[^\e]\e\\\eP1+r%*[^=]=%511[^\e]\e\\",
            fontHex,
            sizeHex) == nullptr &&
        *fontHex && *sizeHex) {
        // decode hex string
        for (const char* p = fontHex; p[0] && p[1]; p += 2) {
            unsigned value;
            if (sscanf(p, "%2x", &value) == 1) {
                ffStrbufAppendC(&fontName, (char) value);
            }
        }
        for (const char* p = sizeHex; p[0] && p[1]; p += 2) {
            unsigned value;
            if (sscanf(p, "%2x", &value) == 1) {
                ffStrbufAppendC(&fontSize, (char) value);
            }
        }
    } else {
        FF_STRBUF_AUTO_DESTROY buf = ffStrbufCreate();
        if (!ffProcessAppendStdOut(&buf, (char* const[]){
                                             exe->chars,
                                             "+kitten",
                                             "query-terminal",
                                             nullptr,
                                         })) {
            ffParsePropLines(buf.chars, "font_family: ", &fontName);
            ffParsePropLines(buf.chars, "font_size: ", &fontSize);
        } else {
            FFpropquery fontQuery[] = {
                { "font_family ", &fontName },
                { "font_size ", &fontSize },
            };

            ffParsePropFileConfigValues("kitty/kitty.conf", 2, fontQuery);

            if (fontName.length == 0) {
                ffStrbufSetS(&fontName, "monospace");
            }
            if (fontSize.length == 0) {
                ffStrbufSetS(&fontSize, "11.0");
            }
        }
    }

    ffFontInitValues(&result->font, fontName.chars, fontSize.chars);

    return true;
}

static bool detectWezterm(const FFstrbuf* exe, FFTerminalFontResult* result) {
    FF_STRBUF_AUTO_DESTROY cli = ffStrbufCreateCopy(exe);
    ffStrbufSubstrBeforeLastC(&cli, '-');

#ifdef _WIN32
    ffStrbufAppendS(&cli, ".exe");
#endif

    FF_STRBUF_AUTO_DESTROY fontName = ffStrbufCreate();

    ffStrbufSetS(&result->error, ffProcessAppendStdOut(&fontName, (char* const[]){ cli.chars, "ls-fonts", "--text", "a", nullptr }));
    if (result->error.length) {
        return false;
    }

    // LeftToRight
    //  0 a    \u{61}       x_adv=7  cells=1  glyph=a,180  wezterm.font("JetBrains Mono", {weight="Regular", stretch="Normal", style="Normal"})
    //                                       <built-in>, BuiltIn
    ffStrbufSubstrAfterFirstC(&fontName, '"');
    ffStrbufSubstrBeforeFirstC(&fontName, '"');

    if (!fontName.length) {
        return false;
    }

    ffFontInitCopy(&result->font, fontName.chars);
    return true;
}

static bool detectTabby(FFTerminalFontResult* result) {
    FF_STRBUF_AUTO_DESTROY fontName = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontSize = ffStrbufCreate();

    FFpropquery fontQuery[] = {
        { "font: ", &fontName },
        { "fontSize: ", &fontSize },
    };

    if (!ffParsePropFileConfigValues("tabby/config.yaml", 2, fontQuery)) {
        return false;
    }

    if (fontName.length == 0) {
        ffStrbufSetS(&fontName, "monospace");
    }
    if (fontSize.length == 0) {
        ffStrbufSetS(&fontSize, "14");
    }

    ffFontInitValues(&result->font, fontName.chars, fontSize.chars);

    return true;
}

static bool detectContour(const FFstrbuf* exe, FFTerminalFontResult* result) {
    FF_STRBUF_AUTO_DESTROY buf = ffStrbufCreate();
    if (ffProcessAppendStdOut(&buf, (char* const[]){ exe->chars, "font-locator", nullptr })) {
        ffStrbufAppendS(&result->error, "`contour font-locator` failed");
        return false;
    }

    //[error] Missing key .logging.enabled. Using default: false.
    //[error] ...
    // Matching fonts using  : Fontconfig
    // Font description      : (family=Sarasa Term SC Nerd weight=Regular slant=Roman spacing=Monospace, strict_spacing=yes)
    // Number of fonts found : 49
    //  path /usr/share/fonts/google-noto/NotoSansMono-Regular.ttf Regular Roman
    //  path ...

    uint32_t index = ffStrbufFirstIndexS(&buf, "Font description      : (family=");
    if (index >= buf.length) {
        return false;
    }
    index += (uint32_t) strlen("Font description      : (family=");
    ffStrbufSubstrBefore(&buf, ffStrbufNextIndexS(&buf, index, " weight="));
    ffFontInitCopy(&result->font, buf.chars + index);
    return true;
}

static bool detectRio(FFTerminalFontResult* terminalFont) {
    // Doc: https://rioterm.com/docs/config#fonts
    FF_STRBUF_AUTO_DESTROY fontName = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontStyle = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontSize = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY commonName = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY config = ffStrbufCreate();

    if (ffSearchUserConfigFile(&instance.state.platform.configDirs, "rio/config.toml", &path) && ffAppendFileBuffer(path.chars, &config)) {
        parseTomlFontConfig(&config, "fonts.", "regular", &fontName, &fontStyle, &fontSize, &commonName);
    }

    // `family` in `[fonts]` overrides the family of all styles
    if (commonName.length > 0) {
        ffStrbufSet(&fontName, &commonName);
    }

    if (fontName.length == 0) {
        ffStrbufAppendS(&fontName, "Cascadia Code");
    }

    if (fontSize.length == 0) {
        ffStrbufAppendS(&fontSize, "14");
    }

    ffFontInitValues(&terminalFont->font, fontName.chars, fontSize.chars);

    return true;
}

#if __APPLE__
static CFPropertyListRef ffIghostvtLoadPlist(const char* path) {
    FF_STRBUF_AUTO_DESTROY buffer = ffStrbufCreate();
    if (!ffAppendFileBuffer(path, &buffer)) return nullptr;
    FF_CFTYPE_AUTO_RELEASE CFDataRef data = CFDataCreate(kCFAllocatorDefault, (const UInt8*) buffer.chars, (CFIndex) buffer.length);
    if (!data) return nullptr;
    return CFPropertyListCreateWithData(kCFAllocatorDefault, data, kCFPropertyListImmutable, nullptr, nullptr);
}

static bool detectIghostvtPlist(const char* path, FFstrbuf* fontName, FFstrbuf* fontNameFallback, FFstrbuf* fontSize, const char* defaultSize) {
    FF_CFTYPE_AUTO_RELEASE CFPropertyListRef plist = ffIghostvtLoadPlist(path);
    if (!plist || CFGetTypeID(plist) != CFDictionaryGetTypeID()) return false;
    CFDictionaryRef dict = (CFDictionaryRef) plist;

    double size = 0;
    if (ffCfDictGetDouble(dict, CFSTR("Terminal.fontSize"), &size) == nullptr) {
        ffStrbufSetF(fontSize, "%g", size);
    } else {
        ffStrbufSetS(fontSize, defaultSize);
    }

    FF_STRBUF_AUTO_DESTROY config = ffStrbufCreate();
    FF_LIST_AUTO_DESTROY configFiles = ffListCreate();
    if (ffCfDictGetString(dict, CFSTR("Terminal.customConfiguration"), &config) == nullptr) {
        // No file path to resolve `config-file` includes against, so only font directives are parsed
        parseGhosttyLines(&config, nullptr, fontName, fontNameFallback, fontSize, &configFiles);
    }

    return true;
}

static void detectIghostvt(FFTerminalFontResult* terminalFont) {
    // Since iGhostVT 1.7.7-479, the app may export its effective Ghostty config for other programs
    // to read. On iOS roothide and rootless both see the literal `/var/mobile` path in shell,
    // while `$HOME` / homeDir differ between root and mobile, so don't derive it from them.
    const char* defaultSize =
#if TARGET_OS_IPHONE
        "10";
#else
        "13";
#endif
    FF_STRBUF_AUTO_DESTROY fontName = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontNameFallback = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontSize = ffStrbufCreate();
    FF_LIST_AUTO_DESTROY configFiles = ffListCreate();
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();

#if TARGET_OS_IPHONE
    ffStrbufSetS(&path, "/var/mobile/Library/Application Support/iGhostVT/config.ghostty");
#else
    ffStrbufSet(&path, &instance.state.platform.homeDir);
    ffStrbufAppendS(&path, "Library/Application Support/iGhostVT/config.ghostty");
#endif
    bool found = parseGhosttyConfig(&path, &fontName, &fontNameFallback, &fontSize, &configFiles);
    if (found) {
        for (uint32_t i = 0; i < configFiles.length; ++i) {
            ffStrbufSet(&path, FF_LIST_GET(FFstrbuf, configFiles, i));
            parseGhosttyConfig(&path, &fontName, &fontNameFallback, &fontSize, &configFiles);
        }
    } else {
        // Older versions (and macOS 1.7.7-479) keep `Terminal.fontSize` and
        // `Terminal.customConfiguration` in UserDefaults of the iOS/macOS app.
        const char* roots[] = {
#if TARGET_OS_IPHONE
            "/var/mobile",
            getenv("HOME"),
            instance.state.platform.homeDir.chars,
#else
            instance.state.platform.homeDir.chars,
#endif
        };

        for (uint32_t i = 0; i < sizeof(roots) / sizeof(roots[0]); ++i) {
            if (!roots[i] || !*roots[i]) continue;
            ffStrbufSetF(&path, "%s/Library/Preferences/wiki.qaq.iGhostVT.plist", roots[i]);
            if ((found = detectIghostvtPlist(path.chars, &fontName, &fontNameFallback, &fontSize, defaultSize)))
                break;
        }
#if TARGET_OS_IPHONE
        if (!found && instance.state.platform.bootstrapRoot.length > 0) {
            ffStrbufSet(&path, &instance.state.platform.bootstrapRoot);
            ffStrbufAppendS(&path, "var/mobile/Library/Preferences/wiki.qaq.iGhostVT.plist");
            detectIghostvtPlist(path.chars, &fontName, &fontNameFallback, &fontSize, defaultSize);
        }
#endif
    }

    FF_LIST_FOR_EACH(FFstrbuf, it, configFiles) {
        ffStrbufDestroy(it);
    }

    // `font-family` is only written when a font is selected; otherwise iGhostVT uses SF Mono
    if (fontName.length == 0)
        ffStrbufSetStatic(&fontName, "SF Mono");
    if (fontSize.length == 0)
        ffStrbufSetS(&fontSize, defaultSize);

    ffFontInitMoveValues(&terminalFont->font, &fontName, &fontSize, nullptr);
    if (fontNameFallback.length > 0)
        ffFontInitValues(&terminalFont->fallback, fontNameFallback.chars, nullptr);
}
#endif

bool ffDetectTerminalFontPlatform(const FFTerminalResult* terminal, FFTerminalFontResult* terminalFont);

static bool detectTerminalFontCommon(const FFTerminalResult* terminal, FFTerminalFontResult* terminalFont) {
    if (ffStrbufStartsWithIgnCaseS(&terminal->processName, "alacritty")) {
        detectAlacritty(terminalFont);
    } else if (ffStrbufStartsWithIgnCaseS(&terminal->processName, "wezterm-gui")) {
        detectWezterm(&terminal->exe, terminalFont);
    } else if (ffStrbufStartsWithIgnCaseS(&terminal->processName, "tabby")) {
        detectTabby(terminalFont);
    } else if (ffStrbufStartsWithIgnCaseS(&terminal->processName, "contour")) {
        detectContour(&terminal->exe, terminalFont);
    } else if (ffStrbufStartsWithIgnCaseS(&terminal->processName, "ghostty")) {
        detectGhostty(terminalFont, "com.mitchellh.ghostty/config.ghostty", "ghostty/config.ghostty");
    } else if (ffStrbufStartsWithIgnCaseS(&terminal->processName, "Muxy")) {
        if (ffStrbufContainS(&terminal->exePath, "/Muxy Beta.app/")) {
            detectGhostty(terminalFont, "Muxy Beta/ghostty.conf", "muxy beta/ghostty.conf");
        } else {
            detectGhostty(terminalFont, "Muxy/ghostty.conf", "muxy/ghostty.conf");
        }
    } else if (ffStrbufStartsWithIgnCaseS(&terminal->processName, "rio")) {
        detectRio(terminalFont);
    }
#if __APPLE__
    else if (ffStrbufStartsWithIgnCaseS(&terminal->processName, "ighostvtd") ||
             ffStrbufIgnCaseEqualS(&terminal->processName, "iGhostVT")) {
        detectIghostvt(terminalFont);
    }
#endif
#ifndef _WIN32
    else if (ffStrbufStartsWithIgnCaseS(&terminal->exe, "/dev/pts/")) {
        ffStrbufAppendS(&terminalFont->error, "Terminal font detection is not supported on PTS");
    } else if (ffStrbufIgnCaseEqualS(&terminal->processName, "kitty")) {
        detectKitty(&terminal->exe, terminalFont);
    } else if (ffStrbufStartsWithIgnCaseS(&terminal->exe, "/dev/tty")) {
        detectTTY(terminalFont);
    }
#endif

    else {
        return false;
    }

    return true;
}

bool ffDetectTerminalFont(FFTerminalFontResult* result) {
    const FFTerminalResult* terminal = ffDetectTerminal();

    if (terminal->processName.length == 0) {
        ffStrbufAppendS(&result->error, "Terminal font needs successful terminal detection");
    }

    else if (!detectTerminalFontCommon(terminal, result)) {
        ffDetectTerminalFontPlatform(terminal, result);
    }

    if (result->error.length == 0 && result->font.pretty.length == 0) {
        ffStrbufAppendF(&result->error, "Unknown terminal: %s", terminal->processName.chars);
    }

    return result->error.length == 0;
}
