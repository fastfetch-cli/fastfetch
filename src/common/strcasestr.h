#pragma once

#ifdef FF_HAVE_CUSTOM_STRCASESTR

    #ifdef __cplusplus
extern "C" {
    #endif

// `strcasestr` is a GNU / BSD extension. The build system provides a fallback implementation when missing.
char* strcasestr(const char* haystack, const char* needle);

    #ifdef __cplusplus
}
    #endif

#endif
