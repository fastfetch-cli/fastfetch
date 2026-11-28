#pragma once

#include "fastfetch.h"

typedef struct FFInstallDateResult {
    uint64_t installTime; // milliseconds since epoch
    const char* source;   // which probe succeeded
} FFInstallDateResult;

const char* ffDetectInstallDate(FFInstallDateResult* result);
