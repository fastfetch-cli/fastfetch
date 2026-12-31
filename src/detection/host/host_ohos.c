#include "host.h"
#include "common/strutil.h"

#include <deviceinfo.h>

const char* ffDetectHost(FFHostResult* host) {
    const char* series = OH_GetProductSeries();
    if (series && *series)
        ffStrbufSetS(&host->family, series);
    else if ((series = OH_GetProductModel()) && *series)
        ffStrbufSetS(&host->family, series);

    const char* marketName = OH_GetMarketName();
    if (marketName && *marketName)
        ffStrbufSetS(&host->name, marketName);
    else if ((marketName = OH_GetProductModel()) && *marketName)
        ffStrbufSetS(&host->name, marketName);

    const char* model = OH_GetProductModel();
    if (model && *model) {
        ffStrbufSetS(&host->version, model);
        if (ffStrbufStartsWithIgnCase(&host->version, &host->name)) {
            ffStrbufSubstrAfter(&host->version, host->name.length);
            ffStrbufTrimLeft(&host->version, ' ');
        }
    }

    const char* vendor = OH_GetManufacture();
    if (vendor && *vendor)
        ffStrbufSetS(&host->vendor, vendor);
    else if ((vendor = OH_GetBrand()) && *vendor)
        ffStrbufSetS(&host->vendor, vendor);

    if (host->vendor.length && !ffStrbufStartsWithIgnCase(&host->name, &host->vendor)) {
        ffStrbufPrependC(&host->name, ' ');
        ffStrbufPrepend(&host->name, &host->vendor);
    }

    return nullptr;
}
