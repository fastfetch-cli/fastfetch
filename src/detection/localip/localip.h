#pragma once

#include "fastfetch.h"
#include "common/networking.h"
#include "modules/localip/option.h"

#ifndef IN6_IS_ADDR_GLOBAL
    /* Global Unicast: 2000::/3 (001...) */
    #define IN6_IS_ADDR_GLOBAL(a) (((a)->s6_addr[0] & 0xE0) == 0x20)
#endif
#ifndef IN6_IS_ADDR_UNIQUE_LOCAL
    /* Unique Local: fc00::/7 (1111 110...) */
    #define IN6_IS_ADDR_UNIQUE_LOCAL(a) (((a)->s6_addr[0] & 0xFE) == 0xFC)
#endif
#ifndef IN6_IS_ADDR_LINKLOCAL
    /* Link-Local: fe80::/10 (1111 1110 10...) */
    #define IN6_IS_ADDR_LINKLOCAL(a) (((a)->s6_addr[0] == 0xFE) && (((a)->s6_addr[1] & 0xC0) == 0x80))
#endif

typedef struct FFLocalIpIpv4Addr {
    union {
        uint32_t addr; // network byte order
        IN_ADDR in;
    };
    int16_t prefixLen; // -1 if unknown
    FFLocalIpIpv4Type type;
} FFLocalIpIpv4Addr;

typedef struct FFLocalIpIpv6Addr {
    union {
        uint8_t addr[16]; // network byte order
        IN6_ADDR in;
    };
    int16_t prefixLen; // -1 if unknown
    FFLocalIpIpv6Type type;
} FFLocalIpIpv6Addr;

typedef struct FFLocalIpResult {
    FFstrbuf name;
    FFlist ipv4; // <FFLocalIpIpv4Addr>
    FFlist ipv6; // <FFLocalIpIpv6Addr>
    FFstrbuf mac;
    FFstrbuf flags;
    int32_t mtu;
    int32_t speed; // in Mbps
    FFLocalIpType defaultRoute;
} FFLocalIpResult;

typedef struct FFLocalIpNIFlag {
    uint32_t flag;
    const char* name;
} FFLocalIpNIFlag;

static inline FFLocalIpIpv4Type ffLocalIpClassifyIpv4(const uint8_t* bytes) {
    if (bytes[0] == 10 || (bytes[0] == 172 && (bytes[1] & 0xF0) == 16) || (bytes[0] == 192 && bytes[1] == 168)) {
        return FF_LOCALIP_IPV4_TYPE_PRIVATE_BIT;
    }
    if (bytes[0] == 169 && bytes[1] == 254) {
        return FF_LOCALIP_IPV4_TYPE_LLA_BIT;
    }
    if (bytes[0] == 0 || bytes[0] == 127 || bytes[0] >= 224 || (bytes[0] == 100 && (bytes[1] & 0xC0) == 64)) {
        return FF_LOCALIP_IPV4_TYPE_UNKNOWN_BIT;
    }
    return FF_LOCALIP_IPV4_TYPE_GLOBAL_BIT;
}

static inline void ffLocalIpDestroyResults(FFlist* results) {
    FF_LIST_FOR_EACH (FFLocalIpResult, result, *results) {
        ffListDestroy(&result->ipv4);
        ffListDestroy(&result->ipv6);
        ffStrbufDestroy(&result->name);
        ffStrbufDestroy(&result->mac);
        ffStrbufDestroy(&result->flags);
    }
}

static inline void ffLocalIpFillNIFlags(FFstrbuf* buf, uint64_t flag, const FFLocalIpNIFlag names[]) {
    for (const FFLocalIpNIFlag* nf = names; flag && nf->name; ++nf) {
        if (flag & nf->flag) {
            if (buf->length > 0) {
                ffStrbufAppendC(buf, ',');
            }
            ffStrbufAppendS(buf, nf->name);
            flag &= ~nf->flag;
        }
    }
}

const char* ffDetectLocalIps(const FFLocalIpOptions* options, FFlist* results);
