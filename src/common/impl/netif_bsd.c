#include "common/netif.h"
#include "common/io.h"

#include <net/if.h>
#include <net/if_dl.h>
#include <netinet/in.h>
#include <stdalign.h>
#include <sys/socket.h>
#include <sys/time.h>

#if defined(__APPLE__) && !__has_include(<net/route.h>)
// The iOS and tvOS SDKs do not ship <net/route.h>, although the routing socket behind it is the same
// on every Darwin platform. Only what this file uses is declared, laid out as in the macOS SDK.
struct rt_metrics {
    uint32_t rmx_locks;
    uint32_t rmx_mtu;
    uint32_t rmx_hopcount;
    int32_t rmx_expire;
    uint32_t rmx_recvpipe;
    uint32_t rmx_sendpipe;
    uint32_t rmx_ssthresh;
    uint32_t rmx_rtt;
    uint32_t rmx_rttvar;
    uint32_t rmx_pksent;
    uint32_t rmx_filler[4];
};

struct rt_msghdr {
    unsigned short rtm_msglen;
    unsigned char rtm_version;
    unsigned char rtm_type;
    unsigned short rtm_index;
    int rtm_flags;
    int rtm_addrs;
    pid_t rtm_pid;
    int rtm_seq;
    int rtm_errno;
    int rtm_use;
    uint32_t rtm_inits;
    struct rt_metrics rtm_rmx;
};

    #define RTF_UP 0x1
    #define RTF_GATEWAY 0x2
    #define RTF_REJECT 0x8
    #define RTM_VERSION 5
    #define RTM_GET 0x4
    #define RTA_DST 0x1
    #define RTA_NETMASK 0x4
    #define RTA_IFP 0x10
    #define RTA_IFA 0x20
    #define RTAX_MAX 8
#else
    #include <net/route.h>
#endif

#define ROUNDUP2(a, n) ((a) > 0 ? (1 + (((a) - 1U) | ((n) - 1))) : (n))

#if __DragonFly__
    // https://github.com/DragonFlyBSD/DragonFlyBSD/blob/cf0aa2f1e47a3f0a6055fe427563cb3f3e627064/sys/net/route.h#L315C9-L315C19
    #define FF_NETIF_ROUTE_ALIGN sizeof(long)
#elif __FreeBSD__
    // https://github.com/freebsd/freebsd-src/blob/e4c0ecba44b20ebb2e4d80978c2cb6d16b730cb9/sys/net/route.h#L368C9-L368C16
    #define FF_NETIF_ROUTE_ALIGN sizeof(long)
#elif __NetBSD__
    // https://github.com/NetBSD/src/blob/29beb637d057520c0ed37ac2cde966f7cc0cadf4/sys/net/route.h#L330
    #define FF_NETIF_ROUTE_ALIGN sizeof(uint64_t)
#elif __OpenBSD__
    // https://github.com/openbsd/src/blob/ca647cfa4ec3ccb8360714bc0ebc32a394f7fb6a/regress/sys/netinet/bindconnect/bindconnect.c#L250
    #define FF_NETIF_ROUTE_ALIGN sizeof(long)
#elif __APPLE__
    // https://github.com/apple-oss-distributions/network_cmds/blob/8f38231438e6a4d16ef8015e97e12c2c05105644/rtsol.tproj/if.c#L243
    #define FF_NETIF_ROUTE_ALIGN sizeof(uint32_t)
#elif __sun
    // https://github.com/illumos/illumos-gate/blob/95b8c88950fa7b19af46bc63230137cf96b0bff7/usr/src/cmd/cmd-inet/usr.sbin/route.c#L339
    #define FF_NETIF_ROUTE_ALIGN sizeof(long)
#else
    #error unknown platform
#endif

#if __sun
    // struct rt_msghdr is 76 bytes and addresses start immediately after it.
    // Align each member to the header's alignment so that no padding is inserted before dst.
    #define FF_NETIF_ROUTE_STRUCT_ALIGN alignof(struct rt_msghdr)
    #define FF_NETIF_ROUTE_TAIL_PAD ((FF_NETIF_ROUTE_ALIGN - (sizeof(struct sockaddr_dl) % FF_NETIF_ROUTE_ALIGN)) % FF_NETIF_ROUTE_ALIGN)
#else
    #define FF_NETIF_ROUTE_STRUCT_ALIGN FF_NETIF_ROUTE_ALIGN
#endif

#define ROUNDUP(a) ROUNDUP2((a), FF_NETIF_ROUTE_ALIGN)

static struct sockaddr*
get_rt_address(struct rt_msghdr* rtm, int desired) {
    struct sockaddr* sa = (struct sockaddr*) (rtm + 1);

    for (int i = 0; i < RTAX_MAX; i++) {
        if (rtm->rtm_addrs & (1 << i)) {
            if ((1 << i) == desired) {
                return sa;
            }

#ifndef __sun
            uint32_t salen = sa->sa_len;
#else
            uint32_t salen;
            // https://github.com/illumos/illumos-gate/blob/95b8c88950fa7b19af46bc63230137cf96b0bff7/usr/src/cmd/cmd-inet/usr.sbin/route.c#L2941
            switch (sa->sa_family) {
                case AF_INET:
                    salen = sizeof(struct sockaddr_in);
                    break;
                case AF_LINK:
                    salen = sizeof(struct sockaddr_dl);
                    break;
                case AF_INET6:
                    salen = sizeof(struct sockaddr_in6);
                    break;
                default:
                    salen = sizeof(struct sockaddr);
                    break;
            }
#endif
            sa = (struct sockaddr*) (ROUNDUP(salen) + (char*) sa);
        }
    }
    return nullptr;
}

static bool getDefaultRoute(int family, int seq, FFNetifDefaultRouteResult* result, bool fillPreferredSourceV4) {
#if defined(__APPLE__) || defined(__sun)
    FF_AUTO_CLOSE_FD int pfRoute = socket(PF_ROUTE, SOCK_RAW, family);
#else
    FF_AUTO_CLOSE_FD int pfRoute = socket(PF_ROUTE, SOCK_RAW, 0);
#endif
    if (pfRoute < 0) {
        return false;
    }

    {
        struct timeval timeout = { 1, 0 };
        setsockopt(pfRoute, SOL_SOCKET, SO_RCVTIMEO, (char*) &timeout, sizeof(timeout));
        setsockopt(pfRoute, SOL_SOCKET, SO_SNDTIMEO, (char*) &timeout, sizeof(timeout));
    }

    pid_t pid = (pid_t) instance.state.platform.pid;

    union {
        struct {
            struct rt_msghdr hdr;
            alignas(FF_NETIF_ROUTE_STRUCT_ALIGN) struct sockaddr_in dst;
            alignas(FF_NETIF_ROUTE_STRUCT_ALIGN) struct sockaddr_in netmask;
            alignas(FF_NETIF_ROUTE_STRUCT_ALIGN) struct sockaddr_dl ifp;
#if __sun
            uint8_t trailingPad[FF_NETIF_ROUTE_TAIL_PAD];
#endif
        } v4;
        struct {
            struct rt_msghdr hdr;
            alignas(FF_NETIF_ROUTE_STRUCT_ALIGN) struct sockaddr_in6 dst;
            alignas(FF_NETIF_ROUTE_STRUCT_ALIGN) struct sockaddr_in6 netmask;
            alignas(FF_NETIF_ROUTE_STRUCT_ALIGN) struct sockaddr_dl ifp;
#if __sun
            uint8_t trailingPad[FF_NETIF_ROUTE_TAIL_PAD];
#endif
        } v6;
    } request = {};

    if (family == AF_INET) {
        request.v4.hdr = (struct rt_msghdr){
            .rtm_type = RTM_GET,
            .rtm_flags = RTF_UP | RTF_GATEWAY,
            .rtm_version = RTM_VERSION,
            .rtm_addrs = RTA_DST | RTA_NETMASK | RTA_IFP,
            .rtm_msglen = sizeof(request.v4),
            .rtm_pid = pid,
            .rtm_seq = seq,
        };
#ifndef __sun
        request.v4.dst.sin_len = sizeof(request.v4.dst);
        request.v4.netmask.sin_len = sizeof(request.v4.netmask);
        request.v4.ifp.sdl_len = sizeof(request.v4.ifp);
#endif
        request.v4.dst.sin_family = AF_INET;
        request.v4.netmask.sin_family = AF_INET;
        request.v4.ifp.sdl_family = AF_LINK;

        if (write(pfRoute, &request.v4, request.v4.hdr.rtm_msglen) != request.v4.hdr.rtm_msglen) {
            return false;
        }
    } else {
        request.v6.hdr = (struct rt_msghdr){
            .rtm_type = RTM_GET,
            .rtm_flags = RTF_UP | RTF_GATEWAY,
            .rtm_version = RTM_VERSION,
            .rtm_addrs = RTA_DST | RTA_NETMASK | RTA_IFP,
            .rtm_msglen = sizeof(request.v6),
            .rtm_pid = pid,
            .rtm_seq = seq,
        };
#ifndef __sun
        request.v6.dst.sin6_len = sizeof(request.v6.dst);
        request.v6.netmask.sin6_len = sizeof(request.v6.netmask);
        request.v6.ifp.sdl_len = sizeof(request.v6.ifp);
#endif
        request.v6.dst.sin6_family = AF_INET6;
        request.v6.netmask.sin6_family = AF_INET6;
        request.v6.ifp.sdl_family = AF_LINK;

        if (write(pfRoute, &request.v6, request.v6.hdr.rtm_msglen) != request.v6.hdr.rtm_msglen) {
            return false;
        }
    }

    struct {
        struct rt_msghdr hdr;
        uint8_t data[1024];
    } response;

    while (true) {
        ssize_t received = read(pfRoute, &response, sizeof(response));
        if (received <= 0 || received < (ssize_t) sizeof(response.hdr)) {
            return false;
        }

        struct rt_msghdr* rtm = &response.hdr;
        if ((size_t) rtm->rtm_msglen < sizeof(*rtm) || rtm->rtm_msglen > (size_t) received ||
            rtm->rtm_seq != seq || rtm->rtm_pid != pid) {
            continue;
        }

        if (rtm->rtm_type != RTM_GET || rtm->rtm_errno != 0 ||
            !(rtm->rtm_flags & RTF_UP) || (rtm->rtm_flags & RTF_REJECT)) {
            return false;
        }

        struct sockaddr_dl* sdl = (struct sockaddr_dl*) get_rt_address(rtm, RTA_IFP);
        if (!sdl || sdl->sdl_family != AF_LINK) {
            return false;
        }
        if (sdl->sdl_nlen > IF_NAMESIZE) {
            return false;
        }

        memcpy(result->ifName, sdl->sdl_data, sdl->sdl_nlen);
        result->ifName[sdl->sdl_nlen] = '\0';
        result->ifIndex = sdl->sdl_index;

        if (fillPreferredSourceV4) {
            struct sockaddr_in* src = (struct sockaddr_in*) get_rt_address(rtm, RTA_IFA);
            if (src && src->sin_family == AF_INET) {
                result->preferredSourceAddrV4 = src->sin_addr.s_addr;
            }
        }

        return true;
    }
}

bool ffNetifGetDefaultRouteImplV4(FFNetifDefaultRouteResult* result) {
    return getDefaultRoute(AF_INET, 1, result, true);
}

bool ffNetifGetDefaultRouteImplV6(FFNetifDefaultRouteResult* result) {
    return getDefaultRoute(AF_INET6, 2, result, false);
}
