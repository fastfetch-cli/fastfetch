#pragma once

#include "common/option.h"

typedef struct FFNpuOptions {
    FFModuleArgs moduleArgs;
} FFNpuOptions;

static_assert(sizeof(FFNpuOptions) <= FF_OPTION_MAX_SIZE, "FFNpuOptions size exceeds maximum allowed size");
