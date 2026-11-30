#pragma once

extern "C" {
#include "fastfetch.h"
}
#include "common/FFlist.hpp"

typedef struct FFCameraResult {
    FFstrbuf name;
    FFstrbuf vendor;
    FFstrbuf id;
    FFstrbuf colorspace;
    uint32_t width;
    uint32_t height;
} FFCameraResult;

extern "C" const char* ffDetectCamera(ff::FFlist<FFCameraResult>* result);
