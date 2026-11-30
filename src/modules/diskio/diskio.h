#pragma once

#include "option.h"

void ffPrepareDiskIO(FFDiskIOOptions* options);
void ffPrepareDiskIOModule(void* storage);

bool ffPrintDiskIO(FFDiskIOOptions* options);
void ffInitDiskIOOptions(FFDiskIOOptions* options);
void ffDestroyDiskIOOptions(FFDiskIOOptions* options);

extern FFModuleBaseInfo ffDiskIOModuleInfo;
