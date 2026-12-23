#pragma once

// Clang 16 does not support the C23 unnamed `...` parameter, so name the first argument.
static inline void ffUnused(int dummy, ...) { (void) dummy; }
#define FF_UNUSED(...) ffUnused(0, __VA_ARGS__);
