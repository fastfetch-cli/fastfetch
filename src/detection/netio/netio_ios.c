#include "netio.h"

#include "common/debug.h"
#include "common/netif.h"
#include "common/mallocHelper.h"

#include <errno.h>
#include <net/if.h>
#include <net/if_dl.h>
#include <sys/socket.h>
#include <sys/sysctl.h>

// The iOS SDK ships no net/if_mib.h (the macOS backend) and no net/route.h, but the BSD
// routing sysctl and struct if_msghdr2 are available and return 64-bit counters.
#ifndef RTM_IFINFO2
    #define RTM_IFINFO2 0x12
#endif

const char* ffNetIOGetIoCounters(FFlist* result, FFNetIOOptions* options) {
    uint32_t defaultRouteIfIndex = ffNetifGetDefaultRouteV4()->ifIndex;

    int mib[6] = { CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, options->defaultRouteOnly ? (int) defaultRouteIfIndex : 0 };
    size_t bufSize = 0;
    if (sysctl(mib, ARRAY_SIZE(mib), nullptr, &bufSize, 0, 0) < 0) {
        FF_DEBUG("sysctl({ CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, ifIndex }, 6, nullptr, &bufSize, 0, 0) failed: %s", strerror(errno));
        return "sysctl({ CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, ifIndex }, 6, nullptr, &bufSize, 0, 0) failed";
    }

    FF_AUTO_FREE struct if_msghdr2* buf = (struct if_msghdr2*) malloc(bufSize);
    if (sysctl(mib, ARRAY_SIZE(mib), buf, &bufSize, 0, 0) < 0) {
        FF_DEBUG("sysctl({ CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, ifIndex }, 6, buf, &bufSize, 0, 0) failed: %s", strerror(errno));
        return "sysctl({ CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, ifIndex }, 6, buf, &bufSize, 0, 0) failed";
    }

    for (struct if_msghdr2* ifm = buf;
        ifm < (struct if_msghdr2*) ((uint8_t*) buf + bufSize) && ifm->ifm_msglen > 0;
        ifm = (struct if_msghdr2*) ((uint8_t*) ifm + ifm->ifm_msglen)) {
        if (ifm->ifm_type != RTM_IFINFO2 || !(ifm->ifm_flags & IFF_RUNNING) || (ifm->ifm_flags & IFF_NOARP)) {
            continue;
        }

        struct sockaddr_dl* sdl = (struct sockaddr_dl*) (ifm + 1);
        assert(sdl->sdl_family == AF_LINK);

        sdl->sdl_data[sdl->sdl_nlen] = 0;

        if (options->namePrefix.length && strncmp(sdl->sdl_data, options->namePrefix.chars, options->namePrefix.length) != 0) {
            continue;
        }

        FFNetIOResult* counters = FF_LIST_ADD(FFNetIOResult, *result);
        *counters = (FFNetIOResult) {
            .name = ffStrbufCreateNS(sdl->sdl_nlen, sdl->sdl_data),
            .txBytes = ifm->ifm_data.ifi_obytes,
            .rxBytes = ifm->ifm_data.ifi_ibytes,
            .txPackets = ifm->ifm_data.ifi_opackets,
            .rxPackets = ifm->ifm_data.ifi_ipackets,
            .txErrors = ifm->ifm_data.ifi_oerrors,
            .rxErrors = ifm->ifm_data.ifi_ierrors,
            .txDrops = (uint64_t) ifm->ifm_snd_drops,
            .rxDrops = ifm->ifm_data.ifi_iqdrops,
            .defaultRoute = sdl->sdl_index == defaultRouteIfIndex,
        };
    }

    return nullptr;
}
