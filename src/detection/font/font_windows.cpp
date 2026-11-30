extern "C" {
#include "font.h"
#include "common/debug.h"
#include "common/windows/unicode.h"
}
#include "common/windows/registry.hpp"

#include <windows.h>

static void generateString(FFFontResult* font) {
    const char* types[] = { "Caption", "Menu", "Message", "Status" };
    for (uint32_t i = 0; i < ARRAY_SIZE(types); ++i) {
        if (i == 0 || !ffStrbufEqual(&font->fonts[i - 1], &font->fonts[i])) {
            if (i > 0) {
                ffStrbufAppendS(&font->display, "], ");
            }
            ffStrbufAppendF(&font->display, "%s [%s", font->fonts[i].chars, types[i]);
        } else {
            ffStrbufAppendS(&font->display, " / ");
            ffStrbufAppendS(&font->display, types[i]);
        }
    }
    ffStrbufAppendC(&font->display, ']');
}

extern "C" const char* ffDetectFontImpl(FFFontResult* result) {
    FF_AUTO_CLOSE_FD HANDLE hKey = nullptr;
    if (!ffRegOpenKeyForRead(HKEY_CURRENT_USER, L"Control Panel\\Desktop\\WindowMetrics", &hKey, nullptr)) {
        FF_DEBUG("ffRegOpenKeyForRead(Control Panel\\Desktop\\WindowMetrics) failed");
        return "ffRegOpenKeyForRead(HKEY_CURRENT_USER\\Control Panel\\Desktop\\WindowMetrics) failed";
    }

    LOGFONTW fonts[4];
    FFArgBuffer fontBuffers[4] = {
        { &fonts[0], sizeof(fonts[0]) },
        { &fonts[1], sizeof(fonts[1]) },
        { &fonts[2], sizeof(fonts[2]) },
        { &fonts[3], sizeof(fonts[3]) },
    };

    const FFRegValueArg args[] = {
        ffRegArg(fontBuffers[0], L"CaptionFont"),
        ffRegArg(fontBuffers[1], L"MenuFont"),
        ffRegArg(fontBuffers[2], L"MessageFont"),
        ffRegArg(fontBuffers[3], L"StatusFont"),
    };
    if (!ffRegReadValues(hKey, ARRAY_SIZE(args), args, nullptr)) {
        FF_DEBUG("ffRegReadValues(CaptionFont/MenuFont/MessageFont/StatusFont) failed");
        return "ffRegReadValues(HKEY_CURRENT_USER\\Control Panel\\Desktop\\WindowMetrics) failed";
    }

    for (uint32_t i = 0; i < ARRAY_SIZE(fonts); ++i) {
        if (fontBuffers[i].length != sizeof(LOGFONTW)) {
            continue; // Invalid data, skip
        }

        LOGFONTW* logFont = &fonts[i];

        ffStrbufSetWS(&result->fonts[i], logFont->lfFaceName);
        if (logFont->lfHeight < 0) {
            ffStrbufAppendF(&result->fonts[i], " (%dpt)", (int) -logFont->lfHeight);
        }
    }

    generateString(result);

    return nullptr;
}
