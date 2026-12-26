#pragma once

#include "common/option.h"

typedef enum FFLocalIpType: uint16_t {
    FF_LOCALIP_TYPE_NONE = 0,
    FF_LOCALIP_TYPE_LOOP_BIT = 1 << 0,
    FF_LOCALIP_TYPE_IPV4_BIT = 1 << 1,
    FF_LOCALIP_TYPE_IPV6_BIT = 1 << 2,
    FF_LOCALIP_TYPE_MAC_BIT = 1 << 3,
    FF_LOCALIP_TYPE_PREFIX_LEN_BIT = 1 << 4,
    FF_LOCALIP_TYPE_MTU_BIT = 1 << 5,
    FF_LOCALIP_TYPE_SPEED_BIT = 1 << 6,
    FF_LOCALIP_TYPE_FLAGS_BIT = 1 << 7,

    FF_LOCALIP_TYPE_COMPACT_BIT = 1 << 10,
    FF_LOCALIP_TYPE_DEFAULT_ROUTE_ONLY_BIT = 1 << 11,
    FF_LOCALIP_TYPE_ALL_IPS_BIT = 1 << 12,
} FFLocalIpType;
static_assert(sizeof(FFLocalIpType) == sizeof(uint16_t), "");

typedef enum FFLocalIpIpv4Type: uint16_t {
    // Address scope; exactly one bit is set for any address, TYPE_MASK is their union
    FF_LOCALIP_IPV4_TYPE_NONE = 0,
    FF_LOCALIP_IPV4_TYPE_GLOBAL_BIT = 1 << 0, // Globally routable unicast
    FF_LOCALIP_IPV4_TYPE_PRIVATE_BIT = 1 << 1, // RFC 1918: 10/8, 172.16/12, 192.168/16
    FF_LOCALIP_IPV4_TYPE_LLA_BIT = 1 << 2, // RFC 3927: 169.254/16
    FF_LOCALIP_IPV4_TYPE_UNKNOWN_BIT = 1 << 3, // Loopback, CGNAT, multicast, reserved, etc.
    FF_LOCALIP_IPV4_TYPE_TYPE_MASK = 0x000F,
} FFLocalIpIpv4Type;
static_assert(sizeof(FFLocalIpIpv4Type) == sizeof(uint16_t), "");

typedef enum FFLocalIpIpv6Type: uint16_t {
    // Address scope; exactly one bit is set for any address, TYPE_MASK is their union
    FF_LOCALIP_IPV6_TYPE_NONE = 0,
    FF_LOCALIP_IPV6_TYPE_GUA_BIT = 1 << 0,
    FF_LOCALIP_IPV6_TYPE_ULA_BIT = 1 << 1,
    FF_LOCALIP_IPV6_TYPE_LLA_BIT = 1 << 2,
    FF_LOCALIP_IPV6_TYPE_UNKNOWN_BIT = 1 << 3, // IPv4-mapped, loopback, etc.
    FF_LOCALIP_IPV6_TYPE_TYPE_MASK = 0x000F,

    // Orthogonal state flags with identical meanings on all platforms. A flag is left unset
    // when the OS does not report that state or when querying the state failed.
    FF_LOCALIP_IPV6_TYPE_PREFERRED_BIT = 1 << 4, // Explicitly marked preferred source address (e.g. IN6_IFF_PREFER_SOURCE)
    FF_LOCALIP_IPV6_TYPE_DEPRECATED_BIT = 1 << 5, // Preferred lifetime expired; avoid for new connections
    FF_LOCALIP_IPV6_TYPE_TEMPORARY_BIT = 1 << 6, // Privacy temporary or random-suffix address
    FF_LOCALIP_IPV6_TYPE_OPTIMISTIC_BIT = 1 << 7, // Optimistic DAD (RFC 4429): usable as a source, lower priority than normal
    FF_LOCALIP_IPV6_TYPE_DETACHED_BIT = 1 << 8, // Link-layer detach state reported by the OS
    FF_LOCALIP_IPV6_TYPE_UNUSABLE_BIT = 1 << 9, // Cannot be used as a source now: failed/duplicate DAD, non-optimistic tentative DAD, or anycast

    // Fallback states: usable candidates that are only used when no non-fallback address exists
    FF_LOCALIP_IPV6_TYPE_FALLBACK_MASK = FF_LOCALIP_IPV6_TYPE_DEPRECATED_BIT | FF_LOCALIP_IPV6_TYPE_TEMPORARY_BIT | FF_LOCALIP_IPV6_TYPE_OPTIMISTIC_BIT | FF_LOCALIP_IPV6_TYPE_DETACHED_BIT,
    FF_LOCALIP_IPV6_TYPE_AUTO = 0xFFFF, // Option value for automatic selection, not a flag mask
} FFLocalIpIpv6Type;
static_assert(sizeof(FFLocalIpIpv6Type) == sizeof(uint16_t), "");

typedef struct FFLocalIpOptions {
    FFModuleArgs moduleArgs;

    FFLocalIpType showType;
    FFLocalIpIpv6Type ipv6Type;
    FFstrbuf namePrefix;
} FFLocalIpOptions;

static_assert(sizeof(FFLocalIpOptions) <= FF_OPTION_MAX_SIZE, "FFLocalIpOptions size exceeds maximum allowed size");
