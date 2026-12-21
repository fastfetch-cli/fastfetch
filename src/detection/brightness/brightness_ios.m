#include "brightness.h"
#include "detection/displayserver/displayserver.h"

#import <UIKit/UIScreen.h>

const char* ffDetectBrightness([[maybe_unused]] FFBrightnessOptions* options, FFlist* result) {
    UIScreen* screen = UIScreen.mainScreen;
    if (!screen) {
        return "UIScreen.mainScreen is nil";
    }

    FFBrightnessResult* brightness = FF_LIST_ADD(FFBrightnessResult, *result);
    brightness->min = 0;
    brightness->max = 1;
    brightness->current = (double) screen.brightness;
    brightness->builtin = true;
    ffStrbufInit(&brightness->name);

    const FFDisplayServerResult* displayServer = ffConnectDisplayServer();
    FF_LIST_FOR_EACH (FFDisplayResult, display, displayServer->displays) {
        if (display->type == FF_DISPLAY_TYPE_BUILTIN || display->type == FF_DISPLAY_TYPE_UNKNOWN) {
            ffStrbufSet(&brightness->name, &display->name);
            break;
        }
    }
    if (brightness->name.length == 0) {
        ffStrbufSetStatic(&brightness->name, "Built-in Display");
    }

    return nullptr;
}
