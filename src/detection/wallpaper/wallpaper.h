#pragma once

#include "fastfetch.h"

typedef struct FFWallpaperResult {
    FFstrbuf name; // monitor or output name; empty when unknown or shared by all monitors
    FFstrbuf path; // file path or identifier of the wallpaper
} FFWallpaperResult;

// Appends one FFWallpaperResult per monitor/output (or a single unnamed one when only a
// global wallpaper can be detected) to `result`. Returns nullptr on success, an error
// message otherwise; on error nothing is appended.
const char* ffDetectWallpaper(FFlist* result);

static inline void ffWallpaperDestroyResults(FFlist* results) {
    FF_LIST_FOR_EACH (FFWallpaperResult, result, *results) {
        ffStrbufDestroy(&result->name);
        ffStrbufDestroy(&result->path);
    }
}
