#pragma once

#include <stddef.h>
#include <string.h>

#ifdef __cplusplus
extern "C" {
#endif

// `memrchr` is a GNU extension and may not be declared by system headers even when the symbol exists.
// glibc declares const-correct C++ overloads when GNU extensions are enabled.
// Otherwise the build system provides a fallback implementation when the symbol is missing.
#if !defined(memrchr) && !(defined(__cplusplus) && defined(__USE_GNU) && defined(__CORRECT_ISO_CPP_STRING_H_PROTO))
void* memrchr(const void* s, int c, size_t n);
#endif

#ifdef __cplusplus
}
#endif
