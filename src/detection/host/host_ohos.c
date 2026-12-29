#include "host.h"
#include "common/settings.h"
#include "common/strutil.h"

const char* ffDetectHost(FFHostResult* host) {
    ffSettingsGetOHOSParameter("const.build.product", &host->family);
    if (host->family.length == 0) {
        ffSettingsGetOHOSParameter("const.product.model", &host->family);
    }

    if (!ffSettingsGetOHOSParameter("const.product.name", &host->name)) {
        ffSettingsGetOHOSParameter("const.product.model", &host->name);
    }

    if (ffSettingsGetOHOSParameter("const.product.model", &host->version)) {
        if (ffStrbufStartsWithIgnCase(&host->version, &host->name)) {
            ffStrbufSubstrAfter(&host->version, host->name.length);
            ffStrbufTrimLeft(&host->version, ' ');
        }
    }

    if (!ffSettingsGetOHOSParameter("const.product.manufacturer", &host->vendor)) {
        ffSettingsGetOHOSParameter("const.product.brand", &host->vendor);
    }

    if (host->vendor.length && !ffStrbufStartsWithIgnCase(&host->name, &host->vendor)) {
        ffStrbufPrependC(&host->name, ' ');
        ffStrbufPrepend(&host->name, &host->vendor);
    }

    // Serial number is a public parameter; the private UDID / boot SN are not readable by apps
    ffSettingsGetOHOSParameter("const.product.oemsn", &host->serial);

    return nullptr;
}
