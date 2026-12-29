#include "os.h"
#include "common/settings.h"

// HarmonyOS has no os-release file. The distribution name and version are served by the
// parameter service through ffSettingsGetOHOSParameter().

void ffDetectOSImpl(FFOSResult* os) {
    ffStrbufSetS(&os->id, "harmonyos");
    ffStrbufSetS(&os->idLike, "harmonyos");
    ffStrbufSetS(&os->name, "HarmonyOS");
    ffStrbufSetS(&os->prettyName, "HarmonyOS");

    FF_STRBUF_AUTO_DESTROY osName = ffStrbufCreate();
    if (!ffSettingsGetOHOSParameter("const.product.os.dist.name", &osName) ||
        !ffStrbufEqualS(&osName, "HarmonyOS")) {
        return;
    }

    FF_STRBUF_AUTO_DESTROY version = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY versionID = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY api = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY prettyName = ffStrbufCreate();
    FF_STRBUF_AUTO_DESTROY buildID = ffStrbufCreate();

    if (ffSettingsGetOHOSParameter("const.product.os.dist.version", &version)) {
        ffStrbufSet(&os->version, &version);
    }
    if (!ffSettingsGetOHOSParameter("const.product.incremental.version", &versionID)) {
        ffStrbufSet(&versionID, &version);
    }
    ffStrbufSet(&os->versionID, &versionID);

    if (ffSettingsGetOHOSParameter("const.ohos.apiversion", &api)) {
        ffStrbufSetF(&os->variant, "API %s", api.chars);
    }

    if (ffSettingsGetOHOSParameter("const.product.software.version.name", &prettyName)) {
        if (versionID.length > 0) {
            ffStrbufAppendC(&prettyName, ' ');
            ffStrbufAppend(&prettyName, &versionID);
        }
        ffStrbufSet(&os->prettyName, &prettyName);
    } else if (version.length > 0) {
        ffStrbufSetF(&os->prettyName, "HarmonyOS %s", version.chars);
    }

    if (ffSettingsGetOHOSParameter("const.product.software.version", &buildID)) {
        ffStrbufSet(&os->buildID, &buildID);
    }
}
