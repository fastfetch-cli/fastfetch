#include "wallpaper.h"

#import <Foundation/Foundation.h>

const char* ffDetectWallpaper(FFstrbuf* result) {
    // iOS has no NSWorkspace and no com.apple.wallpaper store. The active wallpapers are kept in
    // the SpringBoard preferences, one entry per variant (dark / light / none), each carrying a
    // human readable SBWallpaperNameKey.
    NSDictionary* prefs = [NSDictionary dictionaryWithContentsOfFile:@"/var/mobile/Library/Preferences/com.apple.springboard.plist"];
    if (!prefs) {
        return "Failed to read com.apple.springboard.plist";
    }

    NSDictionary* wallpapers = prefs[@"SBHomeScreenWallpapers"];
    if (![wallpapers isKindOfClass:NSDictionary.class]) {
        return "No SBHomeScreenWallpapers found";
    }

    // Prefer the current appearance variant, then fall back to any variant that has a name.
    NSArray* variants = @[@"dark", @"none", @"light"];
    for (NSString* variant in variants) {
        NSDictionary* entry = wallpapers[variant];
        if (![entry isKindOfClass:NSDictionary.class]) continue;
        NSString* name = entry[@"SBWallpaperNameKey"];
        if ([name isKindOfClass:NSString.class] && name.length) {
            ffStrbufSetS(result, name.UTF8String);
            return nullptr;
        }
    }

    // Some iOS versions keep only a single unnamed variant; pick the first named one available.
    for (NSDictionary* entry in wallpapers.allValues) {
        if (![entry isKindOfClass:NSDictionary.class]) continue;
        NSString* name = entry[@"SBWallpaperNameKey"];
        if ([name isKindOfClass:NSString.class] && name.length) {
            ffStrbufSetS(result, name.UTF8String);
            return nullptr;
        }
    }

    return "Failed to detect wallpaper from SpringBoard preferences";
}
