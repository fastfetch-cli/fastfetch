#include "common/netif.h"
#include "common/io.h"
#include "common/strutil.h"

#include <net/if.h>
#include <stdio.h>

bool ffNetifGetDefaultRouteImplV4(FFNetifDefaultRouteResult* result) {
    FF_AUTO_CLOSE_FILE FILE* netRoute = fopen("/proc/route", "r");

    if (!netRoute) {
        return false;
    }

    // TODO: Validate route flags/metric and interface state, and populate preferredSourceAddrV4.
    // skip first line
    FF_UNUSED(fscanf(netRoute, "%*[^\n]\n"));
    unsigned long long destination; //, gateway, flags, refCount, use, metric, mask, mtu, ...
    while (fscanf(netRoute, "%" FF_STR(IF_NAMESIZE) "s%llx%*[^\n]", result->ifName, &destination) == 2) {
        if (destination != 0) {
            continue;
        }
        result->ifIndex = if_nametoindex(result->ifName);
        return true;
    }
    result->ifName[0] = '\0';
    return false;
}

bool ffNetifGetDefaultRouteImplV6(FFNetifDefaultRouteResult* result) {
    // TODO: Implement IPv6 default route detection.
    FF_UNUSED(result);
    return false;
}
