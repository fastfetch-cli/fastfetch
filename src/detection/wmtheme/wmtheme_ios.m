#include "fastfetch.h"
#include "wmtheme.h"

#import <Foundation/Foundation.h>

bool ffDetectWmTheme(FFstrbuf* themeOrError) {
    // A CLI spawned by a daemon has no UIKit scene/window, so UIScreen.mainScreen.traitCollection
    // always reports Light regardless of the system appearance. The real setting is kept by
    // uikitservices in /var/mobile/Library/Preferences/com.apple.uikitservices.userInterfaceStyleMode.plist:
    //   UserInterfaceStyleMode: 100 = Automatic, 1 = Light, 2 = Dark (UIUserInterfaceStyle values)
    //   Override.Style: last resolved style (1 = Light, 2 = Dark) in Automatic mode
    NSDictionary* prefs = [NSDictionary dictionaryWithContentsOfFile:@"/var/mobile/Library/Preferences/com.apple.uikitservices.userInterfaceStyleMode.plist"];
    NSNumber* mode = prefs[@"UserInterfaceStyleMode"];
    if ([mode isKindOfClass:NSNumber.class]) {
        if (mode.integerValue == 2) {
            ffStrbufAppendS(themeOrError, "Dark");
            return true;
        }
        if (mode.integerValue == 1) {
            ffStrbufAppendS(themeOrError, "Light");
            return true;
        }
    }

    NSDictionary* override = prefs[@"Override"];
    NSNumber* style = [override isKindOfClass:NSDictionary.class] ? override[@"Style"] : nil;
    if ([style isKindOfClass:NSNumber.class]) {
        if (style.integerValue == 2) {
            ffStrbufAppendS(themeOrError, "Dark");
            return true;
        }
        if (style.integerValue == 1) {
            ffStrbufAppendS(themeOrError, "Light");
            return true;
        }
    }

    // Automatic mode without a cached resolved style
    ffStrbufAppendS(themeOrError, "Auto");
    return true;
}
