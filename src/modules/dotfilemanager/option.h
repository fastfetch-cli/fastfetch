#pragma once

#include "common/option.h"

typedef struct FFDotfileManagerOptions {
    FFModuleArgs moduleArgs;
} FFDotfileManagerOptions;

static_assert(sizeof(FFDotfileManagerOptions) <= FF_OPTION_MAX_SIZE, "FFDotfileManagerOptions size exceeds maximum allowed size");
