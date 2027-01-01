#include "host.h"
#include "common/debug.h"
#include "common/mallocHelper.h"

#include <cf.h>
#include <odmi.h>
#include <sys/cfgodm.h>

static void getSysAttr(const char* attribute, FFstrbuf* result) {
    int count = 0;
    FF_AUTO_FREE struct CuAt* attr = getattr((char*) "sys0", (char*) attribute, 0, &count);
    if (attr == nullptr) {
        FF_DEBUG("getattr(sys0, %s) failed", attribute);
        return;
    }
    ffStrbufSetS(result, attr->value);
}

const char* ffDetectHost(FFHostResult* host) {
    if (odm_initialize() < 0) {
        FF_DEBUG("odm_initialize() failed: %d", odmerrno);
        return "odm_initialize() failed";
    }

    getSysAttr("modelname", &host->name);       // IBM,9824-22A
    getSysAttr("systemid", &host->serial);      // IBM,0678BCEE1
    getSysAttr("partition_uuid", &host->uuid);

    odm_terminate();

    uint32_t comma = ffStrbufFirstIndexC(&host->name, ',');
    if (comma < host->name.length) {
        ffStrbufSetNS(&host->vendor, comma, host->name.chars);
        ffStrbufSubstrAfter(&host->name, comma);
    }

    // The serial number follows the vendor and a 2 digit plant code
    comma = ffStrbufFirstIndexC(&host->serial, ',');
    if (comma < host->serial.length) {
        ffStrbufSubstrAfter(&host->serial, comma);
        if (host->serial.length == 9) {
            ffStrbufSubstrAfter(&host->serial, 1);
        }
    }

    return nullptr;
}
