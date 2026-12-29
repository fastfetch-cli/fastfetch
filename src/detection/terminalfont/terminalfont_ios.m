#include "terminalfont.h"
#include "common/font.h"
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

bool ffDetectTerminalFontPlatform(const FFTerminalResult* terminal, FFTerminalFontResult* terminalFont) {
    if (ffStrbufIgnCaseEqualS(&terminal->processName, "NewTerm")) {
        detectNewTerm(terminalFont);
    } else {
        return false;
    }
    return true;
}
