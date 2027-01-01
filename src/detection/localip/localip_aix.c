#include "localip.h"
#include "common/debug.h"
#include "common/io.h"
#include "common/mallocHelper.h"
#include "common/netif.h"
#include "common/strutil.h"

#include <net/if.h>
#include <net/if_dl.h>
#include <netinet/in.h>
#include <netinet/in6_var.h>
#include <sys/ioctl.h>
#include <sys/socket.h>

#define FF_LOCALIP_NIFLAG(name) { IFF_##name, #name }

static const FFLocalIpNIFlag niFlagOptions[] = {
    FF_LOCALIP_NIFLAG(UP),
    FF_LOCALIP_NIFLAG(BROADCAST),
    FF_LOCALIP_NIFLAG(DEBUG),
    FF_LOCALIP_NIFLAG(LOOPBACK),
    FF_LOCALIP_NIFLAG(POINTOPOINT),
    FF_LOCALIP_NIFLAG(RUNNING),
    FF_LOCALIP_NIFLAG(NOARP),
    FF_LOCALIP_NIFLAG(PROMISC),
    FF_LOCALIP_NIFLAG(ALLMULTI),
    FF_LOCALIP_NIFLAG(MULTICAST),
    FF_LOCALIP_NIFLAG(NOTRAILERS),
    FF_LOCALIP_NIFLAG(OACTIVE),
    FF_LOCALIP_NIFLAG(SIMPLEX),
    // sentinel
    {},
};

static int16_t countPrefixLength(const uint8_t* mask, size_t size) {
    unsigned prefix = 0;
    for (size_t i = 0; i < size; ++i) {
        prefix += (unsigned) __builtin_popcount(mask[i]);
    }
    return (int16_t) prefix;
}

static FFLocalIpIpv6Type getIpv6Type(const struct in6_addr* addr) {
    if (IN6_IS_ADDR_GLOBAL(addr)) {
        return FF_LOCALIP_IPV6_TYPE_GUA_BIT;
    }
    if (IN6_IS_ADDR_UNIQUE_LOCAL(addr)) {
        return FF_LOCALIP_IPV6_TYPE_ULA_BIT;
    }
    if (IN6_IS_ADDR_LINKLOCAL(addr)) {
        return FF_LOCALIP_IPV6_TYPE_LLA_BIT;
    }
    return FF_LOCALIP_IPV6_TYPE_UNKNOWN_BIT;
}

static int ipv6Rank(FFLocalIpIpv6Type type) {
    return type & FF_LOCALIP_IPV6_TYPE_GUA_BIT ? 4
        : type & FF_LOCALIP_IPV6_TYPE_ULA_BIT  ? 3
        : type & FF_LOCALIP_IPV6_TYPE_LLA_BIT  ? 2
                                             : 1;
}

static FFLocalIpResult* getAdapter(FFlist* results, const char* name, uint32_t flags, const FFLocalIpOptions* options) {
    FF_LIST_FOR_EACH (FFLocalIpResult, item, *results) {
        if (ffStrbufEqualS(&item->name, name)) {
            return item;
        }
    }

    FFLocalIpResult* item = FF_LIST_ADD(FFLocalIpResult, *results);
    ffStrbufInitS(&item->name, name);
    item->ipv4 = ffListCreate();
    item->ipv6 = ffListCreate();
    ffStrbufInit(&item->mac);
    item->flags = ffListCreate();
    item->defaultRoute = FF_LOCALIP_TYPE_NONE;
    item->mtu = -1;
    item->speed = -1;

    if (options->showType & FF_LOCALIP_TYPE_FLAGS_BIT) {
        for (const FFLocalIpNIFlag* nf = niFlagOptions; nf->name; ++nf) {
            if (flags & nf->flag) {
                ffStrbufInitStatic(FF_LIST_ADD(FFstrbuf, item->flags), nf->name);
            }
        }
    }

    if ((options->showType & FF_LOCALIP_TYPE_IPV4_BIT) && ffStrEquals(ffNetifGetDefaultRouteV4()->ifName, name)) {
        item->defaultRoute |= FF_LOCALIP_TYPE_IPV4_BIT;
    }
    if ((options->showType & FF_LOCALIP_TYPE_IPV6_BIT) && ffStrEquals(ffNetifGetDefaultRouteV6()->ifName, name)) {
        item->defaultRoute |= FF_LOCALIP_TYPE_IPV6_BIT;
    }

    return item;
}

// Keep the address that would be used to reach the default route, or the first one
static void selectIpv4(FFLocalIpResult* item) {
    if (item->ipv4.length <= 1) {
        return;
    }

    FFLocalIpIpv4Addr selected = *FF_LIST_FIRST(FFLocalIpIpv4Addr, item->ipv4);
    if (item->defaultRoute & FF_LOCALIP_TYPE_IPV4_BIT) {
        uint32_t preferred = ffNetifGetDefaultRouteV4()->preferredSourceAddrV4;
        FF_LIST_FOR_EACH (FFLocalIpIpv4Addr, addr, item->ipv4) {
            if (preferred != 0 && addr->addr == preferred) {
                selected = *addr;
                break;
            }
        }
    }

    ffListClear(&item->ipv4);
    *FF_LIST_ADD(FFLocalIpIpv4Addr, item->ipv4) = selected;
}

static void selectIpv6(FFLocalIpResult* item, const FFLocalIpOptions* options) {
    const FFLocalIpIpv6Addr* best = nullptr;
    FF_LIST_FOR_EACH (FFLocalIpIpv6Addr, addr, item->ipv6) {
        // AUTO is 0xFFFF, so this scope filter also passes everything in AUTO mode
        if (!(addr->type & options->ipv6Type)) {
            continue;
        }
        if (best == nullptr || ipv6Rank(addr->type) > ipv6Rank(best->type)) {
            best = addr;
        }
    }

    if (best == nullptr) {
        ffListClear(&item->ipv6);
        return;
    }

    FFLocalIpIpv6Addr selected = *best;
    ffListClear(&item->ipv6);
    *FF_LIST_ADD(FFLocalIpIpv6Addr, item->ipv6) = selected;
}

const char* ffDetectLocalIps(const FFLocalIpOptions* options, FFlist* results) {
    FF_AUTO_CLOSE_FD int sockfd = socket(AF_INET, SOCK_DGRAM, 0);
    if (sockfd < 0) {
        FF_DEBUG("socket(AF_INET, SOCK_DGRAM) failed: %s", strerror(errno));
        return "socket(AF_INET, SOCK_DGRAM) failed";
    }
    FF_AUTO_CLOSE_FD int sockfd6 = socket(AF_INET6, SOCK_DGRAM, 0);

    int size = 0;
    if (ioctl(sockfd, SIOCGSIZIFCONF, &size) < 0 || size <= 0) {
        FF_DEBUG("ioctl(SIOCGSIZIFCONF) failed: %s", strerror(errno));
        return "ioctl(SIOCGSIZIFCONF) failed";
    }

    FF_AUTO_FREE char* buf = (char*) malloc((size_t) size);
    struct ifconf ifc = { .ifc_len = size, .ifc_buf = buf };
    if (ioctl(sockfd, SIOCGIFCONF, &ifc) < 0) {
        FF_DEBUG("ioctl(SIOCGIFCONF) failed: %s", strerror(errno));
        return "ioctl(SIOCGIFCONF) failed";
    }

    // The entries have a variable length: the name is followed by a socket address of sa_len bytes
    const char* end = buf + ifc.ifc_len;
    for (const char* p = buf; p + sizeof(((struct ifreq*) nullptr)->ifr_name) + sizeof(struct sockaddr) <= end;) {
        // Entries are not aligned once one of them has an odd length
        struct {
            struct ifreq ifr;
            char extra[UINT8_MAX];
        } entry = {};
        const struct ifreq* ifr = &entry.ifr;
        uint8_t saLen = (uint8_t) p[sizeof(ifr->ifr_name) + offsetof(struct sockaddr, sa_len)];
        size_t addrLen = saLen > sizeof(ifr->ifr_addr) ? saLen : sizeof(ifr->ifr_addr);
        if (p + sizeof(ifr->ifr_name) + addrLen > end) {
            break;
        }
        memcpy(&entry, p, sizeof(ifr->ifr_name) + addrLen);
        p += sizeof(ifr->ifr_name) + addrLen;

        char name[IFNAMSIZ + 1];
        ffStrCopy(name, ifr->ifr_name, sizeof(name));
        sa_family_t family = ifr->ifr_addr.sa_family;

        if (family != AF_INET && family != AF_INET6 && !(family == AF_LINK && (options->showType & FF_LOCALIP_TYPE_MAC_BIT))) {
            continue;
        }

        struct ifreq request = {};
        ffStrCopy(request.ifr_name, name, sizeof(request.ifr_name));
        if (ioctl(sockfd, SIOCGIFFLAGS, &request) < 0) {
            FF_DEBUG("ioctl(SIOCGIFFLAGS) failed for interface %s: %s", name, strerror(errno));
            continue;
        }
        uint32_t flags = (uint32_t) request.ifr_flags;

        if (!(flags & IFF_RUNNING)) {
            continue;
        }

        if ((flags & IFF_LOOPBACK) && !(options->showType & FF_LOCALIP_TYPE_LOOP_BIT)) {
            continue;
        }

        if (options->namePrefix.length && strncmp(name, options->namePrefix.chars, options->namePrefix.length) != 0) {
            continue;
        }

        bool isDefaultRouteV4 = (options->showType & FF_LOCALIP_TYPE_IPV4_BIT) && ffStrEquals(ffNetifGetDefaultRouteV4()->ifName, name);
        bool isDefaultRouteV6 = (options->showType & FF_LOCALIP_TYPE_IPV6_BIT) && ffStrEquals(ffNetifGetDefaultRouteV6()->ifName, name);
        bool defaultRouteOnly = !!(options->showType & FF_LOCALIP_TYPE_DEFAULT_ROUTE_ONLY_BIT);
        if (defaultRouteOnly && !isDefaultRouteV4 && !isDefaultRouteV6) {
            continue;
        }

        FFLocalIpResult* item = getAdapter(results, name, flags, options);

        if (family == AF_INET) {
            if (!(options->showType & FF_LOCALIP_TYPE_IPV4_BIT) || (defaultRouteOnly && !isDefaultRouteV4)) {
                continue;
            }

            FFLocalIpIpv4Addr* addr = FF_LIST_ADD(FFLocalIpIpv4Addr, item->ipv4);
            addr->in = ((const struct sockaddr_in*) &ifr->ifr_addr)->sin_addr;
            addr->type = ffLocalIpClassifyIpv4((const uint8_t*) &addr->in);
            addr->prefixLen = -1;

            memcpy(&request.ifr_addr, &ifr->ifr_addr, sizeof(struct sockaddr_in));
            if (ioctl(sockfd, SIOCGIFNETMASK, &request) == 0) {
                addr->prefixLen = countPrefixLength((const uint8_t*) &((const struct sockaddr_in*) &request.ifr_addr)->sin_addr, sizeof(struct in_addr));
            }
        } else if (family == AF_INET6) {
            if (!(options->showType & FF_LOCALIP_TYPE_IPV6_BIT) || (defaultRouteOnly && !isDefaultRouteV6)) {
                continue;
            }

            const struct sockaddr_in6* sin6 = (const struct sockaddr_in6*) &ifr->ifr_addr;
            FFLocalIpIpv6Addr* addr = FF_LIST_ADD(FFLocalIpIpv6Addr, item->ipv6);
            addr->in = sin6->sin6_addr;
            addr->type = getIpv6Type(&addr->in);
            addr->prefixLen = -1;

            struct in6_ifreq request6 = { .ifr_Addr = *sin6 };
            ffStrCopy(request6.ifr_name, name, sizeof(request6.ifr_name));
            if (sockfd6 >= 0 && ioctl(sockfd6, SIOCGIFNETMASK6, &request6) == 0) {
                addr->prefixLen = countPrefixLength((const uint8_t*) &request6.ifr_Addr.sin6_addr, sizeof(struct in6_addr));
            }
        } else {
            const struct sockaddr_dl* sdl = (const struct sockaddr_dl*) &ifr->ifr_addr;
            if (sdl->sdl_alen == 6 && sdl->sdl_len >= offsetof(struct sockaddr_dl, sdl_data) + sdl->sdl_nlen + 6u) {
                const uint8_t* ptr = (const uint8_t*) LLADDR(sdl);
                ffStrbufSetF(&item->mac, "%02x:%02x:%02x:%02x:%02x:%02x", ptr[0], ptr[1], ptr[2], ptr[3], ptr[4], ptr[5]);
            }
        }
    }

    for (uint32_t i = results->length; i > 0; --i) {
        FFLocalIpResult* item = FF_LIST_GET(FFLocalIpResult, *results, i - 1);

        if (!(options->showType & FF_LOCALIP_TYPE_ALL_IPS_BIT)) {
            selectIpv4(item);
            selectIpv6(item, options);
        }

        if (item->ipv4.length == 0 && item->ipv6.length == 0 && !(options->showType & FF_LOCALIP_TYPE_MAC_BIT)) {
            ffListDestroy(&item->ipv4);
            ffListDestroy(&item->ipv6);
            ffListDestroy(&item->flags);
            ffStrbufDestroy(&item->name);
            ffStrbufDestroy(&item->mac);
            FF_LIST_REMOVE_AT(FFLocalIpResult, *results, i - 1);
            continue;
        }

        if (options->showType & FF_LOCALIP_TYPE_MTU_BIT) {
            struct ifreq request = {};
            ffStrCopy(request.ifr_name, item->name.chars, sizeof(request.ifr_name));
            if (ioctl(sockfd, SIOCGIFMTU, &request) == 0) {
                item->mtu = (int32_t) request.ifr_mtu;
            }
        }
    }

    return nullptr;
}
