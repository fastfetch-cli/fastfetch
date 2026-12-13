#pragma once

#include "common/option.h"

typedef struct FFPowerProfileOptions {
    FFModuleArgs moduleArgs;
} FFPowerProfileOptions;

static_assert(sizeof(FFPowerProfileOptions) <= FF_OPTION_MAX_SIZE, "FFPowerProfileOptions size exceeds maximum allowed size");
