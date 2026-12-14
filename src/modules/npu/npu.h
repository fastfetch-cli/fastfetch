#pragma once

#include "option.h"

bool ffPrintNpu(FFNpuOptions* options);
void ffInitNpuOptions(FFNpuOptions* options);
void ffDestroyNpuOptions(FFNpuOptions* options);

extern FFModuleBaseInfo ffNpuModuleInfo;
