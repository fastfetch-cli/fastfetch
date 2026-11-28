#pragma once

#include "option.h"

bool ffPrintInstallDate(FFInstallDateOptions* options);
void ffInitInstallDateOptions(FFInstallDateOptions* options);
void ffDestroyInstallDateOptions(FFInstallDateOptions* options);

extern FFModuleBaseInfo ffInstallDateModuleInfo;
