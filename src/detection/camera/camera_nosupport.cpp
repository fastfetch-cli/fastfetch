#include "camera.h"

extern "C" const char* ffDetectCamera([[maybe_unused]] ff::FFlist<FFCameraResult>* result) {
    return "Not supported on this platform";
}
