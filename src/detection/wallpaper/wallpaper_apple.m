#include "wallpaper.h"
#include "common/debug.h"
#include "common/settings.h"
#include "detection/displayserver/displayserver.h"

#import <Foundation/Foundation.h>
#import <AppKit/AppKit.h>

#ifdef MAC_OS_X_VERSION_10_15
// Weak-imported SkyLight symbol (SkyLight is already weak-linked by CMake); returns 0 on
// success and fills `uuidOut` with the UUID keyed by the wallpaper store.
[[clang::weak_import]] extern int SLSCopyDisplayUUID(CGDirectDisplayID display, CFUUIDRef* uuidOut);
#endif

static bool detectFromChoices(NSArray* choices, FFstrbuf* result) {
    if (![choices isKindOfClass:NSArray.class] || choices.count == 0) {
        return false;
    }

    NSDictionary* choice = choices[0];
    if (![choice isKindOfClass:NSDictionary.class]) {
        return false;
    }

    NSArray* files = choice[@"Files"];
    if ([files isKindOfClass:NSArray.class] && files.count > 0) {
        NSDictionary* fileEntry = files[0];
        // `relative` is read through a dictionary, which raises an unrecognized selector rather
        // than returning nil when the entry is not one.
        if ([fileEntry isKindOfClass:NSDictionary.class]) {
            NSString* relative = fileEntry[@"relative"];
            if ([relative isKindOfClass:NSString.class]) {
                NSURL* url = [NSURL URLWithString:relative];
                if (url.fileURL && url.path.length > 0) {
                    ffStrbufSetS(result, url.path.UTF8String);
                    return true;
                }
            }
        }
    }

    NSData* configData = choice[@"Configuration"];
    if ([configData isKindOfClass:NSData.class] && configData.length > 0) {
        NSError* plistError = nil;
        NSDictionary* configPlist = [NSPropertyListSerialization propertyListWithData:configData
                                                                              options:NSPropertyListImmutable
                                                                               format:NULL
                                                                                error:&plistError];

        if (!plistError && [configPlist isKindOfClass:NSDictionary.class]) {
            NSDictionary* urlDict = configPlist[@"url"];
            if ([urlDict isKindOfClass:NSDictionary.class]) {
                NSString* relativeUrlString = urlDict[@"relative"];
                if ([relativeUrlString isKindOfClass:NSString.class]) {
                    NSURL* fileUrl = [NSURL URLWithString:relativeUrlString];
                    if (fileUrl.fileURL && fileUrl.path.length > 0) {
                        ffStrbufSetS(result, fileUrl.path.UTF8String);
                        return true;
                    }
                }
            }
        }
    }

    NSString* provider = choice[@"Provider"];
    if ([provider isKindOfClass:NSString.class]) {
        NSString* builtinPrefix = @"com.apple.wallpaper.choice.";
        if ([provider hasPrefix:builtinPrefix]) {
            provider = [provider substringFromIndex:builtinPrefix.length];
        }

        // macOS internal wallpapers
        if ([provider isEqualToString:@"aerials"]) { // Most builtin aerial wallpapers are private
            ffStrbufSetStatic(result, "Built-in aerial photography");
        } else if ([provider isEqualToString:@"default"]) {
            ffStrbufSetStatic(result, "macOS Default Wallpaper");
        } else {
            ffStrbufSetF(result, "Built-in %s wallpaper", provider.UTF8String);
        }
    }

    return result->length > 0;
}

static bool detectFromPlistEntry(NSDictionary* entry, FFstrbuf* result) {
    if (![entry isKindOfClass:NSDictionary.class]) {
        return false;
    }
    NSDictionary* desktop = entry[@"Desktop"];
    if (![desktop isKindOfClass:NSDictionary.class]) {
        return false;
    }
    NSDictionary* content = desktop[@"Content"];
    if (![content isKindOfClass:NSDictionary.class]) {
        return false;
    }
    return detectFromChoices(content[@"Choices"], result);
}

// For Sonoma and later (macOS 14.0+)
// https://github.com/JohnCoates/Aerial/issues/1332
static bool detectFromPlist(NSDictionary* plist, NSString* displayUUID, FFstrbuf* result) {
    // Per-display overrides take precedence over the global default.
    if (displayUUID.length > 0) {
        NSDictionary* displays = plist[@"Displays"];
        if ([displays isKindOfClass:NSDictionary.class] && detectFromPlistEntry(displays[displayUUID], result)) {
            return true;
        }
    }
    return detectFromPlistEntry(plist[@"SystemDefault"], result);
}

#ifdef FF_HAVE_SQLITE3
static bool detectFromSQLiteTable(const char* dbPath, const char* displayColumn, NSString* displayUUID, FFstrbuf* result) {
    NSString* escaped = [displayUUID stringByReplacingOccurrencesOfString:@"'" withString:@"''"];
    FF_STRBUF_AUTO_DESTROY query = ffStrbufCreateF(
        "SELECT value\n"
        "FROM preferences\n"
        "JOIN data ON preferences.data_id=data.ROWID\n"
        "JOIN pictures ON preferences.picture_id=pictures.ROWID\n"
        "JOIN displays ON pictures.display_id=displays.ROWID\n"
        "JOIN spaces ON pictures.space_id=spaces.ROWID\n"
        "WHERE displays.%s='%s' AND key=1",
        displayColumn, escaped.UTF8String);
    return ffSettingsGetSQLite3String(dbPath, query.chars, result);
}

// For Ventura and earlier
// https://stackoverflow.com/questions/301215/getting-desktop-background-on-mac
static bool detectFromSQLite(NSString* displayUUID, FFstrbuf* result) {
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreateCopy(&instance.state.platform.homeDir);
    ffStrbufAppendS(&path, "Library/Application Support/Dock/desktoppicture.db");

    if (displayUUID.length > 0) {
        if (detectFromSQLiteTable(path.chars, "display_uuid", displayUUID, result)) {
            return true;
        }
        if (detectFromSQLiteTable(path.chars, "displayID", displayUUID, result)) {
            return true;
        }
    }

    return ffSettingsGetSQLite3String(path.chars,
            "SELECT value\n"
            "FROM preferences\n"
            "JOIN data ON preferences.data_id=data.ROWID\n"
            "JOIN pictures ON preferences.picture_id=pictures.ROWID\n"
            "JOIN displays ON pictures.display_id=displays.ROWID\n"
            "JOIN spaces ON pictures.space_id=spaces.ROWID\n"
            "WHERE display_id=1 AND space_id=1 AND key=1",
            result);
}
#endif

static bool detectFromNSWorkspace(NSScreen* screen, FFstrbuf* result) {
    // Reliable for user-picked static images.
    NSURL* url = [NSWorkspace.sharedWorkspace desktopImageURLForScreen:screen];
    if (url.fileURL && url.path.length > 0) {
        ffStrbufSetS(result, url.path.UTF8String);
        return true;
    }
    return false;
}

static NSString* getDisplayUUID(CGDirectDisplayID displayId) {
#ifdef MAC_OS_X_VERSION_10_15
    if (!SLSCopyDisplayUUID) {
        return nil;
    }
    CFUUIDRef uuidRef = nullptr;
    if (SLSCopyDisplayUUID(displayId, &uuidRef) != 0 || !uuidRef) {
        return nil;
    }
    CFStringRef stringRef = CFUUIDCreateString(kCFAllocatorDefault, uuidRef);
    CFRelease(uuidRef);
    return stringRef ? CFBridgingRelease(stringRef) : nil;
#else
    return nil;
#endif
}

static void getScreenName(NSScreen* screen, CGDirectDisplayID displayId, const FFDisplayServerResult* ds, FFstrbuf* name) {
    if (ds) {
        FF_LIST_FOR_EACH (FFDisplayResult, display, ds->displays) {
            if (display->id == (uint64_t) displayId) {
                ffStrbufInitCopy(name, &display->name);
                return;
            }
        }
    }
    const char* localizedName = screen.localizedName.UTF8String;
    ffStrbufInitS(name, localizedName ? localizedName : "");
}

const char* ffDetectWallpaper(FFlist* results) {
    NSArray<NSScreen*>* screens = NSScreen.screens;
    if (screens.count == 0) {
        return "Failed to detect wallpaper from NSWorkspace: No screen found";
    }

    const FFDisplayServerResult* ds = ffConnectDisplayServer();

    NSDictionary* plist = nil;
    if (@available(macOS 14.0, *)) {
        NSString* fileName = [NSString stringWithFormat:@"file://%s/Library/Application Support/com.apple.wallpaper/Store/Index.plist", instance.state.platform.homeDir.chars];
        NSError* error = nil;
        NSDictionary* dict = [NSDictionary dictionaryWithContentsOfURL:[NSURL URLWithString:fileName] error:&error];
        if (error || ![dict isKindOfClass:NSDictionary.class]) {
            FF_DEBUG("Failed to read wallpaper plist file");
        } else {
            plist = dict;
        }
    }

    uint32_t added = 0;
    for (NSScreen* screen in screens) {
        CGDirectDisplayID displayId = (CGDirectDisplayID) [screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
        NSString* displayUUID = getDisplayUUID(displayId);

        FF_STRBUF_AUTO_DESTROY path = ffStrbufCreate();
        bool detected = false;
        if (plist) {
            detected = detectFromPlist(plist, displayUUID, &path);
        }
        #ifdef FF_HAVE_SQLITE3
        else {
            detected = detectFromSQLite(displayUUID, &path);
        }
        #endif
        if (!detected) {
            detected = detectFromNSWorkspace(screen, &path);
        }
        if (!detected) {
            FF_DEBUG("Failed to detect wallpaper for display %u", (unsigned) displayId);
            continue;
        }

        FFWallpaperResult* entry = FF_LIST_ADD(FFWallpaperResult, *results);
        getScreenName(screen, displayId, ds, &entry->name);
        ffStrbufInitMove(&entry->path, &path);
        ++added;
    }

    return added > 0 ? nullptr : "Failed to detect the current wallpaper path";
}
