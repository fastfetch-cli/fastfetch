#pragma once

#include "common/apple/cf_helpers.h"

// libMobileGestalt is the private device-information service UIDevice and most of the system
// frameworks are built on. On iOS and tvOS it is the only source for several things fastfetch
// reports -- the kernel calls every A-series SoC "Apple processor", and the tvOS SDK has no IOKit
// to read the device tree with -- so it is used in place of the IORegistry lookups on macOS. Every
// answer used here is readable without entitlements, by mobile as well as by root.
CFTypeRef MGCopyAnswer(CFStringRef question);

static inline const char* ffMGGetString(CFStringRef question, FFstrbuf* result) {
    FF_CFTYPE_AUTO_RELEASE CFTypeRef answer = MGCopyAnswer(question);
    if (!answer) {
        return "MGCopyAnswer() failed";
    }
    return ffCfStrGetString(answer, result);
}

static inline const char* ffMGGetInt64(CFStringRef question, int64_t* result) {
    FF_CFTYPE_AUTO_RELEASE CFTypeRef answer = MGCopyAnswer(question);
    if (!answer) {
        return "MGCopyAnswer() failed";
    }
    return ffCfNumGetInt64(answer, result);
}

static inline const char* ffMGGetDouble(CFStringRef question, double* result) {
    FF_CFTYPE_AUTO_RELEASE CFTypeRef answer = MGCopyAnswer(question);
    if (!answer) {
        return "MGCopyAnswer() failed";
    }
    return ffCfNumGetDouble(answer, result);
}
