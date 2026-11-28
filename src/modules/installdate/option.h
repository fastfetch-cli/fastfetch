#pragma once

#include "common/option.h"

typedef struct FFInstallDateOptions {
    FFModuleArgs moduleArgs;
} FFInstallDateOptions;

static_assert(sizeof(FFInstallDateOptions) <= FF_OPTION_MAX_SIZE, "FFInstallDateOptions size exceeds maximum allowed size");
