#pragma once

#include <assert.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C++" {
namespace ff::detail {
template<typename T, size_t N>
struct ArraySize {
    static_assert(N <= UINT32_MAX, "array is too large");
    static constexpr uint32_t value = static_cast<uint32_t>(N);
};
template<typename T, size_t N>
ArraySize<T, N> arraySizeType(const T (&)[N]) noexcept;
}
}
#define ARRAY_SIZE(x) (decltype(ff::detail::arraySizeType(x))::value)
#else
#ifdef __has_builtin
    #if FF_SUPPORTS_COUNT_OF
        #define ARRAY_SIZE(x) _Countof(x)
    #elif __has_builtin(__is_array)
        #define ARRAY_SIZE(x) ({ static_assert(__is_array(typeof(x)), "Must be an array"); (uint32_t) (sizeof(x) / sizeof(*(x))); })
    #elif __has_builtin(__builtin_types_compatible_p)
        #define ARRAY_SIZE(x) ({ static_assert(!__builtin_types_compatible_p(typeof(x), typeof(&*(x))), "Must not be a pointer"); (uint32_t) (sizeof(x) / sizeof(*(x))); })
    #endif
#endif
#ifndef ARRAY_SIZE
    #define ARRAY_SIZE(x) ((uint32_t) (sizeof(x) / sizeof(*(x))))
#endif
#endif
