#include "common/netif.h"
#include "common/io.h"
#include "common/mallocHelper.h"
#include "common/strutil.h"

#include <arpa/inet.h>
#include <net/if.h>
#include <net/route.h>
#include <stddef.h>
#include <sys/socket.h>
#include <sys/sockio.h>
#include <stdio.h>

// loosely based on Haiku's src/bin/network/route/route.cpp

static bool isRouteAddressValid(const struct sockaddr* sa, uintptr_t base, uintptr_t end, int family) {
    if (sa == nullptr) {
        return true;
    }

    uintptr_t addr = (uintptr_t) sa;
    if (addr < base || addr > end || end - addr < offsetof(struct sockaddr, sa_data)) {
        return false;
    }
    if (sa->sa_len == 0 || addr + sa->sa_len > end) {
        return false;
    }
    return sa->sa_family == family;
}

static bool getDefaultRoute(int family, bool fillPreferredSourceV4, FFNetifDefaultRouteResult* result) {
    FF_AUTO_CLOSE_FD int pfRoute = socket(family, SOCK_DGRAM, 0);
    if (pfRoute < 0) {
        return false;
    }

    struct ifconf config = {};
    config.ifc_len = sizeof(config.ifc_value);
    if (ioctl(pfRoute, SIOCGRTSIZE, &config, sizeof(config)) < 0) {
        return false;
    }

    int size = config.ifc_value;
    if (size <= 0) {
        return false;
    }

    // Zero the buffer so that unused trailing bytes (when the routing table shrinks
    // between SIOCGRTSIZE and SIOCGRTTABLE) cannot be mistaken for a route entry.
    FF_AUTO_FREE void* buffer = calloc((size_t) size, 1);
    if (buffer == nullptr) {
        return false;
    }

    config.ifc_len = size;
    config.ifc_buf = buffer;
    if (ioctl(pfRoute, SIOCGRTTABLE, &config, sizeof(config)) < 0) {
        return false;
    }

    const uintptr_t base = (uintptr_t) buffer;
    const uintptr_t end = base + (size_t) size;
    const size_t kBaseSize = IF_NAMESIZE + sizeof(struct route_entry);

    bool found = false;
    bool bestHasLink = false;
    uint32_t bestMetric = 0;

    for (uintptr_t pos = base; end - pos >= kBaseSize;) {
        struct ifreq* interface = (struct ifreq*) pos;
        struct route_entry* route = &interface->ifr_route;

        size_t addressSize = 0;
        if (route->destination != nullptr) {
            addressSize += route->destination->sa_len;
        }
        if (route->mask != nullptr) {
            addressSize += route->mask->sa_len;
        }
        if (route->gateway != nullptr) {
            addressSize += route->gateway->sa_len;
        }
        const size_t stride = kBaseSize + addressSize;
        if (end - pos < stride) {
            break;
        }

        if ((route->flags & RTF_DEFAULT) != 0 &&
            (route->flags & (RTF_REJECT | RTF_BLACKHOLE | RTF_LOCAL)) == 0 &&
            isRouteAddressValid(route->destination, base, end, family) &&
            isRouteAddressValid(route->mask, base, end, family) &&
            isRouteAddressValid(route->gateway, base, end, family) &&
            isRouteAddressValid(route->source, base, end, family))
        {
            struct ifreq ifRequest = {};
            ffStrCopy(ifRequest.ifr_name, interface->ifr_name, sizeof(ifRequest.ifr_name));
            if (ioctl(pfRoute, SIOCGIFFLAGS, &ifRequest, sizeof(ifRequest)) == 0 &&
                (ifRequest.ifr_flags & IFF_UP) != 0)
            {
                uint32_t metric = 0;
                if (ioctl(pfRoute, SIOCGIFMETRIC, &ifRequest, sizeof(ifRequest)) == 0) {
                    metric = (uint32_t) ifRequest.ifr_metric;
                }
                bool hasLink = (ifRequest.ifr_flags & IFF_LINK) != 0;

                // The kernel orders default routes by link speed; prefer routes with a link
                // first (as the kernel does), then the lowest interface metric, then the
                // kernel's ordering.
                if (!found || (hasLink && !bestHasLink) ||
                    (hasLink == bestHasLink && metric < bestMetric)) {
                    found = true;
                    bestHasLink = hasLink;
                    bestMetric = metric;
                    ffStrCopy(result->ifName, interface->ifr_name, sizeof(result->ifName));
                    result->ifIndex = if_nametoindex(interface->ifr_name);
                    result->preferredSourceAddrV4 = 0;
                    if (fillPreferredSourceV4 && route->source != nullptr &&
                        route->source->sa_len >= offsetof(struct sockaddr_in, sin_addr) + sizeof(struct in_addr)) {
                        result->preferredSourceAddrV4 = ((const struct sockaddr_in*) route->source)->sin_addr.s_addr;
                    }
                }
            }
        }

        pos += stride;
    }

    return found;
}

bool ffNetifGetDefaultRouteImplV4(FFNetifDefaultRouteResult* result) {
    return getDefaultRoute(AF_INET, true, result);
}

bool ffNetifGetDefaultRouteImplV6(FFNetifDefaultRouteResult* result) {
    return getDefaultRoute(AF_INET6, false, result);
}
