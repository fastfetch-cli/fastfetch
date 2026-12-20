#pragma once

#include "fastfetch.h"

typedef struct FFNpuDevice {
    FFstrbuf name;      // Marketing name, e.g. "AMD NPU Strix Halo", "Apple Neural Engine"
    uint32_t frequency; // Maximum frequency in MHz; 0 when the platform doesn't expose it
    uint32_t coreCount; // Number of cores / AIE columns; 0 when the platform doesn't expose it
} FFNpuDevice;

const char* ffDetectNpu(FFlist* devices /* List of FFNpuDevice */);
