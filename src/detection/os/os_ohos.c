#include "os.h"

#include <deviceinfo.h>

// HarmonyOS has no os-release file; version details come from the official deviceinfo NDK API.

void ffDetectOSImpl(FFOSResult* os) {
    ffStrbufSetS(&os->id, "harmonyos");
    ffStrbufSetS(&os->idLike, "harmonyos");

    const char* distName = OH_GetDistributionOSName();
    if (distName && *distName)
        ffStrbufSetS(&os->name, distName);
    else
        ffStrbufSetS(&os->name, "HarmonyOS");

    const char* distVersion = OH_GetDistributionOSVersion();
    if (!distVersion || !*distVersion)
        distVersion = OH_GetDisplayVersion();
    if (distVersion && *distVersion)
        ffStrbufSetS(&os->version, distVersion);

    const char* incremental = OH_GetIncrementalVersion();
    if (incremental && *incremental)
        ffStrbufSetS(&os->versionID, incremental);
    else if (distVersion && *distVersion)
        ffStrbufSetS(&os->versionID, distVersion);

    int apiVersion = OH_GetSdkApiVersion();
    if (apiVersion > 0)
        ffStrbufSetF(&os->variant, "API %d", apiVersion);

    if (os->name.length && os->version.length)
        ffStrbufSetF(&os->prettyName, "%s %s", os->name.chars, os->version.chars);
    else
        ffStrbufSetS(&os->prettyName, "HarmonyOS");

    const char* displayVersion = OH_GetDisplayVersion();
    if (displayVersion && *displayVersion)
        ffStrbufSetS(&os->buildID, displayVersion);
}
