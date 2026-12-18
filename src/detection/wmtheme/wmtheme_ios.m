#include "fastfetch.h"
#include "wmtheme.h"

#import <UIKit/UIScreen.h>

bool ffDetectWmTheme(FFstrbuf* themeOrError) {
    // iOS has no window-manager accent color preference. The system-wide appearance is exposed
    // through the trait collection of the main screen instead of AppleInterfaceStyle.
    if (@available(iOS 13.0, *)) {
        UIUserInterfaceStyle style = UIScreen.mainScreen.traitCollection.userInterfaceStyle;
        ffStrbufAppendS(themeOrError, style == UIUserInterfaceStyleDark ? "Dark" : "Light");
    } else {
        ffStrbufAppendS(themeOrError, "Light");
    }

    return true;
}
