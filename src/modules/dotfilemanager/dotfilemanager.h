#pragma once

#include "option.h"

bool ffPrintDotfileManager(FFDotfileManagerOptions* options);
void ffInitDotfileManagerOptions(FFDotfileManagerOptions* options);
void ffDestroyDotfileManagerOptions(FFDotfileManagerOptions* options);

extern FFModuleBaseInfo ffDotfileManagerModuleInfo;
