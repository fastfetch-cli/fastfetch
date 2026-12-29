#include "wallpaper.h"

#include <string.h>
#import <Foundation/Foundation.h>

// iOS 17+ (PosterKit / WallpaperKit) stores the active wallpaper as a poster configuration.
// LockScreenColorConfigurations.plist is an NSKeyedArchiver plist whose PFServerPosterPath records
// hold `file://.../versions/N/contents/` URLs. Those URL strings are plain ASCII in the binary
// plist, so scanning the raw bytes avoids resolving CFKeyedArchiverUID records (whose accessor is
// private). Each contents directory's `com.apple.posterkit.provider.contents.userInfo` names the
// `.wallpaper` bundle, whose `Wallpaper.plist` carries the human readable `name`.
static NSString* detectPosterWallpaper(void) {
    NSData* data = [NSData dataWithContentsOfFile:@"/var/mobile/Library/SpringBoard/LockScreenColorConfigurations.plist"];
    if (!data) {
        return nil;
    }

    const char* bytes = (const char*) data.bytes;
    size_t len = data.length;
    size_t pos = 0;
    NSString* fallback = nil;
    while (pos + 7 < len) {
        const char* start = memmem(bytes + pos, len - pos, "file://", 7);
        if (!start) break;
        size_t off = (size_t) (start - bytes);
        const char* end = memmem(start, len - off, "/contents/", 10);
        if (end) {
            size_t urlLen = (size_t) ((end + 10) - start);
            NSString* raw = [[NSString alloc] initWithBytes:start length:urlLen encoding:NSUTF8StringEncoding];
            NSString* contents = [NSURL URLWithString:raw].path;
            if (contents.length > 0) {
                NSDictionary* userInfo = [NSDictionary dictionaryWithContentsOfFile:[contents stringByAppendingPathComponent:@"com.apple.posterkit.provider.contents.userInfo"]];
                NSString* fileName = userInfo[@"wallpaperRepresentingFileName"];
                if ([fileName isKindOfClass:NSString.class] && fileName.length > 0) {
                    NSString* bundle = [contents stringByAppendingPathComponent:fileName];
                    NSDictionary* wallpaper = [NSDictionary dictionaryWithContentsOfFile:[bundle stringByAppendingPathComponent:@"Wallpaper.plist"]];
                    NSString* name = wallpaper[@"name"];
                    if ([name isKindOfClass:NSString.class] && name.length > 0) {
                        return name;
                    }
                    NSDictionary* info = [NSDictionary dictionaryWithContentsOfFile:[bundle stringByAppendingPathComponent:@"Info.plist"]];
                    NSString* bundleName = info[@"CFBundleDisplayName"] ?: info[@"CFBundleName"];
                    if ([bundleName isKindOfClass:NSString.class] && bundleName.length > 0) {
                        return bundleName;
                    }
                    return fileName;
                }
                NSString* identifier = userInfo[@"wallpaperRepresentingIdentifier"];
                if (!fallback && [identifier isKindOfClass:NSString.class] && identifier.length > 0) {
                    fallback = identifier;
                }
            }
        }
        pos = off + 7;
    }
    return fallback;
}

static const char* detectLegacyWallpaper(FFstrbuf* result) {
    // Older iOS versions and user-selected photo wallpapers keep SBWallpaperNameKey in the
    // SpringBoard preferences, one entry per variant (dark / light / none).
    NSDictionary* prefs = [NSDictionary dictionaryWithContentsOfFile:@"/var/mobile/Library/Preferences/com.apple.springboard.plist"];
    if (!prefs) {
        return "Failed to read com.apple.springboard.plist";
    }

    NSDictionary* wallpapers = prefs[@"SBHomeScreenWallpapers"];
    if (![wallpapers isKindOfClass:NSDictionary.class]) {
        return "No SBHomeScreenWallpapers found";
    }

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

static const char* detectWallpaperPath(FFstrbuf* result) {
    NSString* name = detectPosterWallpaper();
    if (name.length > 0) {
        ffStrbufSetS(result, name.UTF8String);
        return nullptr;
    }
    return detectLegacyWallpaper(result);
}

const char* ffDetectWallpaper(FFlist* results) {
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
    const char* error = detectWallpaperPath(&path);
    if (error != nullptr) {
        return error;
    }

    FFWallpaperResult* entry = FF_LIST_ADD(FFWallpaperResult, *results);
    ffStrbufInit(&entry->monitorName);
    ffStrbufInitMove(&entry->path, &path);
    ffStrbufInit(&entry->name);
    return nullptr;
}
