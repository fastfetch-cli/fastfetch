#include "os.h"
#include "common/io.h"

void ffDetectOSImpl(FFOSResult* os) {
    ffStrbufSetStatic(&os->name, "AIX");
    ffStrbufSetStatic(&os->id, "aix");
    ffStrbufSet(&os->versionID, &instance.state.platform.sysinfo.release);
    ffStrbufSet(&os->buildID, &instance.state.platform.sysinfo.version);

    // V.R.M.F of bos.rte, where M is the technology level: 7.3.4.0
    char level[32];
    ssize_t len = ffReadFileData("/usr/lpp/bos/aix_release.level", sizeof(level) - 1, level);
    if (len > 0) {
        level[len] = '\0';
        unsigned version, release, techLevel;
        if (sscanf(level, "%u.%u.%u", &version, &release, &techLevel) == 3) {
            ffStrbufSetF(&os->version, "%u.%u TL%u", version, release, techLevel);
        }
    }

    if (os->version.length == 0) {
        ffStrbufSet(&os->version, &os->versionID);
    }

    ffStrbufSetF(&os->prettyName, "AIX %s", os->version.chars);
}
