#include "detection/dns/dns.h"

#include "common/apple/cf_helpers.h"
#include "common/debug.h"

#include <dlfcn.h>

// SystemConfiguration's SCDynamicStore API is marked unavailable on iOS in the SDK headers,
// although the framework exports it and it answers the same State:/Network/Global/DNS entry
// macOS reads. Resolve the three functions at runtime instead of including the header.
typedef struct __SCDynamicStore* SCDynamicStoreRef;
typedef SCDynamicStoreRef (*SCDynamicStoreCreateFn)(CFAllocatorRef, CFStringRef, void*, void*);
typedef CFStringRef (*SCDynamicStoreKeyCreateNetworkGlobalEntityFn)(CFAllocatorRef, CFStringRef, CFStringRef);
typedef CFPropertyListRef (*SCDynamicStoreCopyValueFn)(SCDynamicStoreRef, CFStringRef);

static struct {
    bool initialized;
    SCDynamicStoreCreateFn create;
    SCDynamicStoreKeyCreateNetworkGlobalEntityFn createKey;
    SCDynamicStoreCopyValueFn copyValue;
} api;

static void loadApi(void) {
    if (api.initialized) {
        return;
    }
    api.initialized = true;

    void* handle = dlopen("/System/Library/Frameworks/SystemConfiguration.framework/SystemConfiguration", RTLD_LAZY);
    if (!handle) {
        return;
    }
    api.create = (SCDynamicStoreCreateFn) dlsym(handle, "SCDynamicStoreCreate");
    api.createKey = (SCDynamicStoreKeyCreateNetworkGlobalEntityFn) dlsym(handle, "SCDynamicStoreKeyCreateNetworkGlobalEntity");
    api.copyValue = (SCDynamicStoreCopyValueFn) dlsym(handle, "SCDynamicStoreCopyValue");
}

const char* ffDetectDNS(FFDNSOptions* options, FFlist* results) {
    loadApi();

    if (!api.create || !api.createKey || !api.copyValue) {
        return "SystemConfiguration SCDynamicStore API is not available";
    }

    FF_CFTYPE_AUTO_RELEASE SCDynamicStoreRef store = api.create(kCFAllocatorDefault, CFSTR("fastfetch"), nullptr, nullptr);
    if (!store) {
        return "SCDynamicStoreCreate() failed";
    }

    FF_CFTYPE_AUTO_RELEASE CFStringRef key = api.createKey(kCFAllocatorDefault, CFSTR("State:"), CFSTR("DNS"));
    if (!key) {
        return "SCDynamicStoreKeyCreateNetworkGlobalEntity() failed";
    }

    FF_CFTYPE_AUTO_RELEASE CFDictionaryRef dict = api.copyValue(store, key);
    if (!dict) {
        return "Failed to get DNS configuration from SystemConfiguration";
    }

    CFArrayRef dnsServers = CFDictionaryGetValue(dict, CFSTR("ServerAddresses"));
    if (!dnsServers || CFGetTypeID(dnsServers) != CFArrayGetTypeID()) {
        return "No DNS servers found";
    }

    FF_STRBUF_AUTO_DESTROY buffer = ffStrbufCreate();
    for (CFIndex i = 0; i < CFArrayGetCount(dnsServers); i++) {
        if (ffCfStrGetString(CFArrayGetValueAtIndex(dnsServers, i), &buffer) == nullptr) {
            if ((ffStrbufContainC(&buffer, ':') && !(options->showType & FF_DNS_TYPE_IPV6_BIT)) ||
                (ffStrbufContainC(&buffer, '.') && !(options->showType & FF_DNS_TYPE_IPV4_BIT))) {
                continue;
            }

            FFstrbuf* item = FF_LIST_ADD(FFstrbuf, *results);
            ffStrbufInitMove(item, &buffer);
            FF_DEBUG("Found DNS server: %s", item->chars);
        }
    }

    if (results->length == 0) {
        return "No DNS servers found";
    }

    return nullptr;
}
