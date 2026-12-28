#include "terminalfont.h"
#include "common/font.h"
#include "common/properties.h"
#include "detection/terminalshell/terminalshell.h"

#include <stdlib.h>
#import <Foundation/Foundation.h>

static void detectNewTerm(FFTerminalFontResult* terminalFont) {
    // NewTerm (ws.hbang.Terminal) keeps its settings in ~/Library/Preferences. In a jailbroken
    // shell HOME is /var/jb/var/mobile, while the passwd entry (used for homeDir) is /var/mobile,
    // so try both plus the absolute jailbroken path.
    const char* candidates[] = {
        "/var/jb/var/mobile/Library/Preferences/ws.hbang.Terminal.plist",
        "/var/mobile/Library/Preferences/ws.hbang.Terminal.plist",
    };
    const char* home = getenv("HOME");
    FF_STRBUF_AUTO_DESTROY homePath = ffStrbufCreate();

    NSDictionary* dict = nil;
    for (uint32_t i = 0; i < sizeof(candidates) / sizeof(candidates[0]); ++i) {
        dict = [NSDictionary dictionaryWithContentsOfFile:@(candidates[i])];
        if (dict) break;
    }
    if (!dict && home) {
        ffStrbufSetF(&homePath, "%s/Library/Preferences/ws.hbang.Terminal.plist", home);
        dict = [NSDictionary dictionaryWithContentsOfFile:@(homePath.chars)];
    }
    if (!dict) {
        ffStrbufSetF(&homePath, "%s/Library/Preferences/ws.hbang.Terminal.plist", instance.state.platform.homeDir.chars);
        dict = [NSDictionary dictionaryWithContentsOfFile:@(homePath.chars)];
    }
    if (!dict) {
        ffStrbufAppendS(&terminalFont->error, "Failed to read NewTerm preferences");
        return;
    }

    NSString* fontName = dict[@"fontName"];
    if (![fontName isKindOfClass:NSString.class] || fontName.length == 0) {
        ffStrbufAppendS(&terminalFont->error, "NewTerm `fontName` not found");
        return;
    }

    // NewTerm stores the size under different keys on iPhone / iPad.
    NSNumber* fontSize = dict[@"fontSizePad"];
    if (![fontSize isKindOfClass:NSNumber.class]) {
        fontSize = dict[@"fontSizePhone"];
    }
    FF_STRBUF_AUTO_DESTROY size = ffStrbufCreate();
    if ([fontSize isKindOfClass:NSNumber.class]) {
        ffStrbufSetF(&size, "%g", fontSize.floatValue);
    } else {
        ffStrbufSetStatic(&size, "11");
    }

    ffFontInitValues(&terminalFont->font, fontName.UTF8String, size.chars);
}

static void detectIghostvt(FFTerminalFontResult* terminalFont) {
    // iGhostVT keeps `Terminal.fontSize` (base size, default 10 on iOS) and
    // `Terminal.customConfiguration` (user Ghostty lines) in UserDefaults of the iOS app,
    // which lives in the rootfs home rather than the jailbreak bootstrap home. Per-tab zoom
    // is a runtime session attribute and is not persisted to disk.
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    NSDictionary* dict = nil;

    ffStrbufSetS(&path, "/var/mobile/Library/Preferences/wiki.qaq.iGhostVT.plist");
    dict = [NSDictionary dictionaryWithContentsOfFile:@(path.chars)];

    const char* homes[] = { getenv("HOME"), instance.state.platform.homeDir.chars };
    for (uint32_t i = 0; i < sizeof(homes) / sizeof(homes[0]) && !dict; ++i) {
        if (homes[i] == nullptr || *homes[i] == '\0') continue;
        ffStrbufSetF(&path, "%s/Library/Preferences/wiki.qaq.iGhostVT.plist", homes[i]);
        dict = [NSDictionary dictionaryWithContentsOfFile:@(path.chars)];
    }

    if (!dict && instance.state.platform.exePath.length > 0) {
        ffStrbufSet(&path, &instance.state.platform.exePath);
        ffStrbufSubstrBeforeLastC(&path, '/');
        ffStrbufSubstrBeforeLastC(&path, '/');
        ffStrbufSubstrBeforeLastC(&path, '/');
        ffStrbufAppendS(&path, "/var/mobile/Library/Preferences/wiki.qaq.iGhostVT.plist");
        dict = [NSDictionary dictionaryWithContentsOfFile:@(path.chars)];
    }

    FF_STRBUF_AUTO_DESTROY fontName = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontNameFallback = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY fontSize = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY config = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY temp = ffStrbufCreate();

    NSNumber* sizeNumber = dict[@"Terminal.fontSize"];
    if ([sizeNumber isKindOfClass:NSNumber.class]) {
        ffStrbufSetF(&fontSize, "%g", sizeNumber.floatValue);
    } else {
        ffStrbufSetStatic(&fontSize, "10");
    }

    NSString* customConfig = dict[@"Terminal.customConfiguration"];
    if ([customConfig isKindOfClass:NSString.class] && customConfig.length > 0) {
        ffStrbufSetS(&config, customConfig.UTF8String);
        char* line = nullptr;
        size_t len = 0;
        while (ffStrbufGetline(&line, &len, &config)) {
            if (ffParsePropLine(line, "font-family =", &temp)) {
                // Ghostty appends to a fallback list; the first entry is the primary font.
                if (temp.length == 0) {
                    ffStrbufClear(&fontName);
                    ffStrbufClear(&fontNameFallback);
                } else if (fontName.length == 0) {
                    ffStrbufSet(&fontName, &temp);
                } else if (fontNameFallback.length == 0) {
                    ffStrbufSet(&fontNameFallback, &temp);
                }
                ffStrbufClear(&temp);
            } else if (ffParsePropLine(line, "font-size =", &temp)) {
                ffStrbufDestroy(&fontSize);
                ffStrbufInitMove(&fontSize, &temp);
            }
        }
    }

    if (fontName.length == 0) {
        ffStrbufSetStatic(&fontName, "JetBrainsMono Nerd Font");
    }

    ffFontInitMoveValues(&terminalFont->font, &fontName, &fontSize, nullptr);
    if (fontNameFallback.length > 0) {
        ffFontInitValues(&terminalFont->fallback, fontNameFallback.chars, nullptr);
    }
}

bool ffDetectTerminalFontPlatform(const FFTerminalResult* terminal, FFTerminalFontResult* terminalFont) {
    if (ffStrbufIgnCaseEqualS(&terminal->processName, "NewTerm")) {
        detectNewTerm(terminalFont);
    } else if (ffStrbufIgnCaseEqualS(&terminal->processName, "ighostvtd-io") ||
               ffStrbufIgnCaseEqualS(&terminal->processName, "ighostvtd") ||
               ffStrbufIgnCaseEqualS(&terminal->processName, "iGhostVT")) {
        detectIghostvt(terminalFont);
    } else {
        return false;
    }
    return true;
}
