#include "common/font.h"
#include "common/apple/cf_helpers.h"
#include "font.h"

#import <UIKit/UIFont.h>
#import <CoreText/CTFont.h>

static void generateString(FFFontResult* font) {
    if (font->fonts[0].length > 0) {
        ffStrbufAppend(&font->display, &font->fonts[0]);
        ffStrbufAppendS(&font->display, " [System]");
        if (font->fonts[1].length > 0)
            ffStrbufAppendS(&font->display, ", ");
    }

    if (font->fonts[1].length > 0) {
        ffStrbufAppend(&font->display, &font->fonts[1]);
        ffStrbufAppendS(&font->display, " [User]");
    }
}

static void appendUIFontFamily(FFstrbuf* result, UIFont* font) {
    if (font.familyName) {
        ffStrbufAppendS(result, font.familyName.UTF8String);
    }
}

static void appendCTFontFamily(FFstrbuf* result, CTFontUIFontType type) {
    FF_CFTYPE_AUTO_RELEASE CTFontRef font = CTFontCreateUIFontForLanguage(type, 12, nullptr);
    if (!font) {
        return;
    }
    FF_CFTYPE_AUTO_RELEASE CFStringRef family = CTFontCopyFamilyName(font);
    if (family) {
        ffStrbufAppendS(result, [(__bridge NSString*) family UTF8String]);
    }
}

const char* ffDetectFontImpl(FFFontResult* result) {
    appendUIFontFamily(&result->fonts[0], [UIFont systemFontOfSize:12]);
    appendCTFontFamily(&result->fonts[1], kCTFontUIFontUser);
    appendUIFontFamily(&result->fonts[2], [UIFont monospacedSystemFontOfSize:12 weight:UIFontWeightRegular]);
    appendCTFontFamily(&result->fonts[3], kCTFontUIFontUserFixedPitch);
    generateString(result);

    return nullptr;
}
