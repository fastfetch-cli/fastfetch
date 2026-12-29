#include "cursor.h"
#include "common/debug.h"

// OHOS NDK oh_input_manager.h uses OH_PixelmapNative without providing its typedef in C mode
typedef struct OH_PixelmapNative OH_PixelmapNative;
#include <multimodalinput/oh_input_manager.h>
#include <multimodalinput/oh_pointer_style.h>

// Weak references keep fastfetch startable on OHOS versions older than API 22.
// Every call site checks the function pointer before calling it.
__attribute__((weak)) Input_CursorInfo* OH_Input_CursorInfo_Create(void);
__attribute__((weak)) void OH_Input_CursorInfo_Destroy(Input_CursorInfo** cursorInfo);
__attribute__((weak)) Input_Result OH_Input_GetCursorInfo(Input_CursorInfo* cursorInfo, OH_PixelmapNative** pixelmap);
__attribute__((weak)) Input_Result OH_Input_CursorInfo_GetStyle(Input_CursorInfo* cursorInfo, Input_PointerStyle* style);
__attribute__((weak)) Input_Result OH_Input_CursorInfo_GetSizeLevel(Input_CursorInfo* cursorInfo, int32_t* sizeLevel);
__attribute__((weak)) Input_Result OH_Input_CursorInfo_GetColor(Input_CursorInfo* cursorInfo, uint32_t* color);
__attribute__((weak)) Input_Result OH_Input_GetPointerStyle(int32_t windowId, int32_t* pointerStyle);

static const char* cursorOhosStyleName(int32_t style) {
    switch (style) {
        case DEFAULT: return "Default";
        case EAST: return "East";
        case WEST: return "West";
        case SOUTH: return "South";
        case NORTH: return "North";
        case WEST_EAST: return "West-East";
        case NORTH_SOUTH: return "North-South";
        case NORTH_EAST: return "North-East";
        case NORTH_WEST: return "North-West";
        case SOUTH_EAST: return "South-East";
        case SOUTH_WEST: return "South-West";
        case NORTH_EAST_SOUTH_WEST: return "North-East/South-West";
        case NORTH_WEST_SOUTH_EAST: return "North-West/South-East";
        case CROSS: return "Cross";
        case CURSOR_COPY: return "Copy";
        case CURSOR_FORBID: return "Forbid";
        case COLOR_SUCKER: return "Color Sucker";
        case HAND_GRABBING: return "Hand Grabbing";
        case HAND_OPEN: return "Hand Open";
        case HAND_POINTING: return "Hand Pointing";
        case HELP: return "Help";
        case MOVE: return "Move";
        case RESIZE_LEFT_RIGHT: return "Resize Left-Right";
        case RESIZE_UP_DOWN: return "Resize Up-Down";
        case SCREENSHOT_CHOOSE: return "Screenshot Choose";
        case SCREENSHOT_CURSOR: return "Screenshot";
        case TEXT_CURSOR: return "Text";
        case ZOOM_IN: return "Zoom In";
        case ZOOM_OUT: return "Zoom Out";
        case MIDDLE_BTN_EAST: return "Middle Button East";
        case MIDDLE_BTN_WEST: return "Middle Button West";
        case MIDDLE_BTN_SOUTH: return "Middle Button South";
        case MIDDLE_BTN_NORTH: return "Middle Button North";
        case MIDDLE_BTN_NORTH_SOUTH: return "Middle Button North-South";
        case MIDDLE_BTN_NORTH_EAST: return "Middle Button North-East";
        case MIDDLE_BTN_NORTH_WEST: return "Middle Button North-West";
        case MIDDLE_BTN_SOUTH_EAST: return "Middle Button South-East";
        case MIDDLE_BTN_SOUTH_WEST: return "Middle Button South-West";
        case MIDDLE_BTN_NORTH_SOUTH_WEST_EAST: return "Middle Button All Directions";
        case HORIZONTAL_TEXT_CURSOR: return "Horizontal Text";
        case CURSOR_CROSS: return "Cursor Cross";
        case CURSOR_CIRCLE: return "Circle";
        case LOADING: return "Loading";
        case RUNNING: return "Running";
        case MIDDLE_BTN_EAST_WEST: return "Middle Button East-West";
        case RUNNING_LEFT: return "Running Left";
        case RUNNING_RIGHT: return "Running Right";
        case AECH_DEVELOPER_DEFINED_ICON: return "Custom Circle";
        case SCREENRECORDER_CURSOR: return "Screen Recorder";
        case LASER_CURSOR: return "Laser";
        case LASER_CURSOR_DOT: return "Laser Dot";
        case LASER_CURSOR_DOT_RED: return "Laser Dot Red";
        case DEVELOPER_DEFINED_ICON: return "Custom";
        default: return nullptr;
    }
}

void ffDetectCursor(FFCursorResult* result) {
    if (!OH_Input_CursorInfo_Create || !OH_Input_CursorInfo_Destroy || !OH_Input_GetCursorInfo ||
        !OH_Input_CursorInfo_GetStyle || !OH_Input_CursorInfo_GetSizeLevel || !OH_Input_CursorInfo_GetColor) {
        ffStrbufSetS(&result->error, "OH_Input_CursorInfo_* NDK symbols are unavailable");
        return;
    }

    Input_CursorInfo* info = OH_Input_CursorInfo_Create();
    if (!info) {
        ffStrbufSetS(&result->error, "OH_Input_CursorInfo_Create() failed");
        return;
    }

    Input_Result rc = OH_Input_GetCursorInfo(info, nullptr);
    if (rc != INPUT_SUCCESS) {
        FF_DEBUG("OH_Input_GetCursorInfo() returned %d", (int) rc);
        OH_Input_CursorInfo_Destroy(&info);

        // The global cursor info needs a visible pointer; fall back to the global window's
        // default pointer style, which is available even on touch-only devices.
        if (OH_Input_GetPointerStyle) {
            int32_t style = 0;
            if (OH_Input_GetPointerStyle(-1, &style) == INPUT_SUCCESS) {
                const char* name = cursorOhosStyleName(style);
                if (name)
                    ffStrbufSetS(&result->theme, name);
                else
                    ffStrbufAppendF(&result->theme, "Style %d", style);
                return;
            }
        }
        ffStrbufSetS(&result->error, "OH_Input_GetCursorInfo() failed");
        return;
    }

    int32_t style = DEFAULT;
    int32_t sizeLevel = 0;
    uint32_t color = 0;
    if (OH_Input_CursorInfo_GetStyle(info, (Input_PointerStyle*) &style) == INPUT_SUCCESS) {
        const char* name = cursorOhosStyleName(style);
        if (name)
            ffStrbufSetS(&result->theme, name);
        else
            ffStrbufAppendF(&result->theme, "Style %d", style);
    }
    if (OH_Input_CursorInfo_GetColor(info, &color) == INPUT_SUCCESS) {
        if (result->theme.length > 0)
            ffStrbufAppendS(&result->theme, ", ");
        ffStrbufAppendF(&result->theme, "#%08X", color);
    }
    if (OH_Input_CursorInfo_GetSizeLevel(info, &sizeLevel) == INPUT_SUCCESS && sizeLevel > 0) {
        if (result->theme.length > 0)
            ffStrbufAppendS(&result->theme, ", ");
        ffStrbufAppendF(&result->theme, "size level %d", sizeLevel);
    }

    OH_Input_CursorInfo_Destroy(&info);
}
