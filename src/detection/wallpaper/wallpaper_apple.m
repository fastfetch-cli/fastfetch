#include "wallpaper.h"
#include "common/debug.h"
#include "common/io.h"
#include "common/settings.h"
#include "detection/displayserver/displayserver.h"

#include <libproc.h>
#include <sys/proc_info.h>

#import <Foundation/Foundation.h>
#import <AppKit/AppKit.h>

#ifdef MAC_OS_X_VERSION_10_15
// Weak-imported SkyLight symbol (SkyLight is already weak-linked by CMake); returns 0 on
// success and fills `uuidOut` with the UUID keyed by the wallpaper store.
[[clang::weak_import]] extern int SLSCopyDisplayUUID(CGDirectDisplayID display, CFUUIDRef* uuidOut);
#endif

// Built-in aerial wallpapers are identified by an `assetID` in the choice's Configuration plist.
// That ID is a category (or subcategory / individual asset) in the aerials manifest, whose
// `localizedNameKey` is resolved through the accompanying TVIdleScreenStrings bundle.
static NSString* getLocalizedAerialString(NSString* key, NSString* bundlePath) {
    NSString* resources = [bundlePath stringByAppendingPathComponent:@"Contents/Resources"];
    if (![NSFileManager.defaultManager fileExistsAtPath:resources]) {
        resources = bundlePath;
    }

    NSLocale* locale = NSLocale.currentLocale;
    NSArray<NSString*>* languages = @[locale.localeIdentifier, locale.languageCode, @"en"];

    NSDictionary* loctable = [NSDictionary dictionaryWithContentsOfFile:[resources stringByAppendingPathComponent:@"Localizable.nocache.loctable"]];
    if ([loctable isKindOfClass:NSDictionary.class]) {
        for (NSString* language in languages) {
            NSDictionary* table = loctable[language];
            if (![table isKindOfClass:NSDictionary.class]) continue;
            NSString* value = table[key];
            if ([value isKindOfClass:NSString.class] && value.length > 0) {
                return value;
            }
        }
    }

    for (NSString* language in languages) {
        NSString* path = [[resources stringByAppendingPathComponent:[language stringByAppendingString:@".lproj"]]
            stringByAppendingPathComponent:@"Localizable.nocache.strings"];
        NSDictionary* strings = [NSDictionary dictionaryWithContentsOfFile:path];
        NSString* value = strings[key];
        if ([value isKindOfClass:NSString.class] && value.length > 0) {
            return value;
        }
    }

    return nil;
}

static bool detectAerialName(NSString* assetID, FFstrbuf* result) {
    if (assetID.length == 0) {
        return false;
    }

    static NSMutableDictionary<NSString*, id>* cache;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        cache = [NSMutableDictionary new];
    });
    id cached = cache[assetID];
    if (cached) {
        if (cached == NSNull.null) {
            return false;
        }
        ffStrbufSetS(result, ((NSString*) cached).UTF8String);
        return true;
    }

    NSArray<NSString*>* manifestDirs = @[
        [NSString stringWithFormat:@"%s/Library/Application Support/com.apple.wallpaper/aerials/manifest", instance.state.platform.homeDir.chars],
        @"/System/Library/ExtensionKit/Extensions/WallpaperAerialsExtension.appex/Contents/Resources",
        @"/Library/Application Support/com.apple.idleassetsd/Customer",
    ];

    const char* target = assetID.UTF8String;
    for (NSString* dir in manifestDirs) {
        FF_STRBUF_AUTO_DESTROY json = ffStrbufCreate();
        if (!ffReadFileBuffer([dir stringByAppendingPathComponent:@"entries.json"].UTF8String, &json)) {
            continue;
        }
        yyjson_doc* doc = yyjson_read(json.chars, json.length, 0);
        if (!doc) {
            continue;
        }

        const char* nameKey = nullptr;
        yyjson_val* root = yyjson_doc_get_root(doc);
        if (yyjson_is_obj(root)) {
            yyjson_val* categories = yyjson_obj_get(root, "categories");
            yyjson_val* cat;
            size_t idx, max;
            yyjson_arr_foreach(categories, idx, max, cat) {
                const char* id = yyjson_get_str(yyjson_obj_get(cat, "id"));
                if (id && strcmp(id, target) == 0) {
                    nameKey = yyjson_get_str(yyjson_obj_get(cat, "localizedNameKey"));
                    break;
                }
                yyjson_val* subcategories = yyjson_obj_get(cat, "subcategories");
                yyjson_val* sub;
                size_t subIdx, subMax;
                yyjson_arr_foreach(subcategories, subIdx, subMax, sub) {
                    const char* subId = yyjson_get_str(yyjson_obj_get(sub, "id"));
                    if (subId && strcmp(subId, target) == 0) {
                        nameKey = yyjson_get_str(yyjson_obj_get(sub, "localizedNameKey"));
                        break;
                    }
                }
                if (nameKey) break;
            }
            if (!nameKey) {
                yyjson_val* assets = yyjson_obj_get(root, "assets");
                yyjson_val* asset;
                yyjson_arr_foreach(assets, idx, max, asset) {
                    const char* id = yyjson_get_str(yyjson_obj_get(asset, "id"));
                    if (id && strcmp(id, target) == 0) {
                        nameKey = yyjson_get_str(yyjson_obj_get(asset, "localizedNameKey"));
                        break;
                    }
                }
            }
        }

        if (nameKey) {
            NSString* key = @(nameKey);
            NSString* localized = getLocalizedAerialString(key, [dir stringByAppendingPathComponent:@"TVIdleScreenStrings.bundle"]);
            NSString* name = localized.length > 0 ? localized : key;
            cache[assetID] = name;
            ffStrbufSetS(result, name.UTF8String);
            yyjson_doc_free(doc);
            return true;
        }

        yyjson_doc_free(doc);
    }

    cache[assetID] = NSNull.null;
    return false;
}

// For shuffling aerial categories, `assetID` names a category rather than a single file.
// The concrete .mov currently being played is kept open by WallpaperAerialsExtension, so its
// path can be recovered from the process's open vnode descriptors via libproc.
static bool detectOpenAerialVideo(FFstrbuf* result) {
    int pids[4096];
    int count = proc_listallpids(pids, sizeof(pids));
    if (count <= 0) {
        return false;
    }

    static const char extensionName[] = "WallpaperAerialsExtension";
    for (int i = 0; i < count; i++) {
        char procPath[PROC_PIDPATHINFO_MAXSIZE];
        int len = proc_pidpath(pids[i], procPath, sizeof(procPath));
        if (len <= (int) sizeof(extensionName) - 1) {
            continue;
        }
        if (strcmp(procPath + len - (sizeof(extensionName) - 1), extensionName) != 0) {
            continue;
        }

        struct proc_fdinfo fds[4096];
        int fdCount = proc_pidinfo(pids[i], PROC_PIDLISTFDS, 0, fds, sizeof(fds));
        for (int j = 0; j < fdCount / (int) sizeof(struct proc_fdinfo); j++) {
            if (fds[j].proc_fdtype != PROX_FDTYPE_VNODE) {
                continue;
            }
            struct vnode_fdinfowithpath vi;
            if (proc_pidfdinfo(pids[i], fds[j].proc_fd, PROC_PIDFDVNODEPATHINFO, &vi, sizeof(vi)) <= 0) {
                continue;
            }
            size_t pathLen = strlen(vi.pvip.vip_path);
            if (pathLen > 4 && strcmp(vi.pvip.vip_path + pathLen - 4, ".mov") == 0) {
                ffStrbufSetS(result, vi.pvip.vip_path);
                return true;
            }
        }
    }
    return false;
}

static bool detectAerialVideoPath(NSString* assetID, FFstrbuf* result) {
    // A specific asset ID maps directly to a downloaded .mov named after the UUID.
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreateCopy(&instance.state.platform.homeDir);
    ffStrbufAppendS(&path, "Library/Application Support/com.apple.wallpaper/aerials/videos/");
    ffStrbufAppendS(&path, assetID.UTF8String);
    ffStrbufAppendS(&path, ".mov");
    if (ffPathExists(path.chars, FF_PATHTYPE_FILE)) {
        ffStrbufSetS(result, path.chars);
        return true;
    }

    return detectOpenAerialVideo(result);
}

static bool detectAerialDisplayName(NSString* assetID, const FFstrbuf* path, FFstrbuf* result) {
    // Prefer the name of the concrete video; fall back to the selected category's name.
    const char* slash = strrchr(path->chars, '/');
    const char* base = slash ? slash + 1 : path->chars;
    const char* dot = strrchr(base, '.');
    if (dot && dot > base) {
        NSString* assetUuid = [[NSString alloc] initWithBytes:base length:(NSUInteger)(dot - base) encoding:NSUTF8StringEncoding];
        if (detectAerialName(assetUuid, result)) {
            return true;
        }
    }
    return detectAerialName(assetID, result);
}

static bool detectFromChoices(NSArray* choices, FFstrbuf* path, FFstrbuf* wallpaperName) {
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
                    ffStrbufSetS(path, url.path.UTF8String);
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
                        ffStrbufSetS(path, fileUrl.path.UTF8String);
                        return true;
                    }
                }
            }

            NSString* assetID = configPlist[@"assetID"];
            if ([assetID isKindOfClass:NSString.class]) {
                bool hasPath = detectAerialVideoPath(assetID, path);
                if (detectAerialDisplayName(assetID, path, wallpaperName)) {
                    return true;
                }
                if (hasPath) {
                    return true;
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
            ffStrbufSetStatic(wallpaperName, "Built-in aerial photography");
        } else if ([provider isEqualToString:@"default"]) {
            ffStrbufSetStatic(wallpaperName, "macOS Default Wallpaper");
        } else {
            ffStrbufSetF(wallpaperName, "Built-in %s wallpaper", provider.UTF8String);
        }
    }

    return path->length > 0 || wallpaperName->length > 0;
}

static bool detectFromPlistEntry(NSDictionary* entry, FFstrbuf* path, FFstrbuf* wallpaperName) {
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
    return detectFromChoices(content[@"Choices"], path, wallpaperName);
}

// For Sonoma and later (macOS 14.0+)
// https://github.com/JohnCoates/Aerial/issues/1332
static bool detectFromPlist(NSDictionary* plist, NSString* displayUUID, FFstrbuf* path, FFstrbuf* wallpaperName) {
    // Per-display overrides take precedence over the global default.
    if (displayUUID.length > 0) {
        NSDictionary* displays = plist[@"Displays"];
        if ([displays isKindOfClass:NSDictionary.class] && detectFromPlistEntry(displays[displayUUID], path, wallpaperName)) {
            return true;
        }
    }
    return detectFromPlistEntry(plist[@"SystemDefault"], path, wallpaperName);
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
        FF_STRBUF_AUTO_DESTROY wallpaperName = ffStrbufCreate();
        bool detected = false;
        if (plist) {
            detected = detectFromPlist(plist, displayUUID, &path, &wallpaperName);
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
        getScreenName(screen, displayId, ds, &entry->monitorName);
        ffStrbufInitMove(&entry->path, &path);
        ffStrbufInitMove(&entry->name, &wallpaperName);
        ++added;
    }

    return added > 0 ? nullptr : "Failed to detect the current wallpaper path";
}
