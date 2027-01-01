#include "netio.h"
#include "common/debug.h"
#include "common/mallocHelper.h"
#include "common/netif.h"
#include "common/strutil.h"

#include <errno.h>
#include <libperfstat.h>
#include <net/if_types.h>

const char* ffNetIOGetIoCounters(FFlist* result, FFNetIOOptions* options) {
    int count = perfstat_netinterface(nullptr, nullptr, sizeof(perfstat_netinterface_t), 0);
    if (count < 0) {
        FF_DEBUG("perfstat_netinterface() failed: %s", strerror(errno));
        return "perfstat_netinterface() failed";
    }
    if (count == 0) {
        return nullptr;
    }

    FF_AUTO_FREE perfstat_netinterface_t* interfaces = (perfstat_netinterface_t*) calloc((size_t) count, sizeof(*interfaces));
    perfstat_id_t first = { .name = FIRST_NETINTERFACE };
    count = perfstat_netinterface(&first, interfaces, sizeof(*interfaces), count);
    if (count < 0) {
        FF_DEBUG("perfstat_netinterface() failed: %s", strerror(errno));
        return "perfstat_netinterface() failed";
    }

    const char* defaultRouteIfName = ffNetifGetDefaultRouteV4()->ifName;

    for (int i = 0; i < count; ++i) {
        interfaces[i].name[sizeof(interfaces[i].name) - 1] = '\0';
        const perfstat_netinterface_t* interface = &interfaces[i];

        if (interface->type == IFT_LOOP) {
            continue;
        }

        if (options->namePrefix.length && strncmp(interface->name, options->namePrefix.chars, options->namePrefix.length) != 0) {
            continue;
        }

        bool isDefaultRoute = ffStrEquals(interface->name, defaultRouteIfName);
        if (options->defaultRouteOnly && !isDefaultRoute) {
            continue;
        }

        FFNetIOResult* counters = FF_LIST_ADD(FFNetIOResult, *result);
        *counters = (FFNetIOResult) {
            .name = ffStrbufCreateS(interface->name),
            .txBytes = interface->obytes,
            .rxBytes = interface->ibytes,
            .txPackets = interface->opackets,
            .rxPackets = interface->ipackets,
            .txErrors = interface->oerrors,
            .rxErrors = interface->ierrors,
            .txDrops = interface->xmitdrops,
            .rxDrops = interface->if_iqdrops,
            .defaultRoute = isDefaultRoute,
        };

        if (options->defaultRouteOnly) {
            break;
        }
    }

    return nullptr;
}
