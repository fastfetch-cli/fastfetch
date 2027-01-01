#include "bios.h"
#include "common/debug.h"
#include "common/mallocHelper.h"

#include <cf.h>
#include <odmi.h>
#include <sys/cfgodm.h>

const char* ffDetectBios(FFBiosResult* bios) {
    if (odm_initialize() < 0) {
        FF_DEBUG("odm_initialize() failed: %d", odmerrno);
        return "odm_initialize() failed";
    }

    // IBM,FW1110.20 (OB1110_130)
    int count = 0;
    FF_AUTO_FREE struct CuAt* attr = getattr((char*) "sys0", (char*) "fwversion", 0, &count);
    if (attr != nullptr) {
        ffStrbufSetS(&bios->version, attr->value);
    }

    odm_terminate();

    if (attr == nullptr) {
        FF_DEBUG("getattr(sys0, fwversion) failed");
        return "getattr(sys0, fwversion) failed";
    }

    uint32_t comma = ffStrbufFirstIndexC(&bios->version, ',');
    if (comma < bios->version.length) {
        ffStrbufSetNS(&bios->vendor, comma, bios->version.chars);
        ffStrbufSubstrAfter(&bios->version, comma);
    }

    uint32_t paren = ffStrbufFirstIndexC(&bios->version, '(');
    if (paren < bios->version.length) {
        ffStrbufSetS(&bios->release, bios->version.chars + paren + 1);
        ffStrbufTrimRight(&bios->release, ')');
        ffStrbufSubstrBefore(&bios->version, paren);
        ffStrbufTrimRightSpace(&bios->version);
    }

    ffStrbufSetStatic(&bios->type, "System Firmware");

    return nullptr;
}
