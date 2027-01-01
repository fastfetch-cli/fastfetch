#pragma once

#ifdef FF_HAVE_CUSTOM_VASPRINTF

    #include <stdarg.h>

    #ifdef __cplusplus
extern "C" {
    #endif

// `vasprintf` is a GNU / BSD extension. The build system provides a fallback implementation when missing.
int vasprintf(char** strp, const char* format, va_list arguments);

    #ifdef __cplusplus
}
    #endif

#endif
