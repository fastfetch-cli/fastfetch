#pragma once

#include "option.h"

bool ffPrintPowerProfile(FFPowerProfileOptions* options);
void ffInitPowerProfileOptions(FFPowerProfileOptions* options);
void ffDestroyPowerProfileOptions(FFPowerProfileOptions* options);

extern FFModuleBaseInfo ffPowerProfileModuleInfo;
