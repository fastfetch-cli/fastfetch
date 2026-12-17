#include "os.h"
#include "common/sysctl.h"
#include "common/strutil.h"

#include <stdlib.h>
#include <TargetConditionals.h>
#import <Foundation/Foundation.h>

static void parseSystemVersion(FFOSResult* os) {
    // ProductName is no use here: it still reads "iPhone OS" on every iPad and "Apple TVOS" on tvOS
    NSError* error;
    NSDictionary* dict = [NSDictionary dictionaryWithContentsOfURL:[NSURL fileURLWithPath:@"/System/Library/CoreServices/SystemVersion.plist"]
                                                             error:&error];
    if (!dict) {
        return;
    }

    NSString* value;
    if ((value = dict[@"ProductVersion"])) {
        ffStrbufSetS(&os->version, value.UTF8String);
    }
    if ((value = dict[@"ProductBuildVersion"])) {
        ffStrbufSetS(&os->buildID, value.UTF8String);
    }
}

void ffDetectOSImpl(FFOSResult* os) {
    // The sysctls are what sw_vers reads; only fall back to the plist if they are unavailable
    ffSysctlGetString("kern.osproductversion", &os->version);
    ffSysctlGetString("kern.osversion", &os->buildID);

    if (__builtin_expect(os->version.length == 0 || os->buildID.length == 0, 0)) {
        parseSystemVersion(os);
    }

#if TARGET_OS_TV
    ffStrbufSetStatic(&os->name, "tvOS");
    ffStrbufSetStatic(&os->id, "tvos");
#else
    // iPadOS is the name of iOS on iPad from 13.0 on
    FF_STRBUF_AUTO_DESTROY machine = ffStrbufCreate();
    ffSysctlGetString("hw.machine", &machine);
    if (ffStrbufStartsWithS(&machine, "iPad") && strtoul(os->version.chars, nullptr, 10) >= 13) {
        ffStrbufSetStatic(&os->name, "iPadOS");
        ffStrbufSetStatic(&os->id, "ipados");
    } else {
        ffStrbufSetStatic(&os->name, "iOS");
        ffStrbufSetStatic(&os->id, "ios");
    }
#endif

    // Selects the Apple logo, which no logo of these platforms' own replaces
    ffStrbufSetStatic(&os->idLike, "macos");

    ffStrbufSet(&os->versionID, &os->version);

    if (os->buildID.length > 0) {
        ffStrbufSetF(&os->prettyName, "%s %s (%s)", os->name.chars, os->version.chars, os->buildID.chars);
    } else {
        ffStrbufSetF(&os->prettyName, "%s %s", os->name.chars, os->version.chars);
    }
}
