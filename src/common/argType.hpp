#pragma once

extern "C" {
#include "common/argType.h"
}

#include <type_traits>

namespace ff::detail {

template<typename T>
struct ArgTraits;

#define FF_ARG_TRAIT(cppType, argType) \
    template<> struct ArgTraits<cppType> { static constexpr FFArgType type = argType; }

FF_ARG_TRAIT(uint32_t, FF_ARG_TYPE_UINT);
FF_ARG_TRAIT(uint64_t, FF_ARG_TYPE_UINT64);
FF_ARG_TRAIT(uint16_t, FF_ARG_TYPE_UINT16);
FF_ARG_TRAIT(uint8_t, FF_ARG_TYPE_UINT8);
FF_ARG_TRAIT(int32_t, FF_ARG_TYPE_INT);
FF_ARG_TRAIT(FFstrbuf, FF_ARG_TYPE_STRBUF);
FF_ARG_TRAIT(float, FF_ARG_TYPE_FLOAT);
FF_ARG_TRAIT(double, FF_ARG_TYPE_DOUBLE);
FF_ARG_TRAIT(bool, FF_ARG_TYPE_BOOL);
FF_ARG_TRAIT(FFArgBuffer, FF_ARG_TYPE_BUFFER);

#undef FF_ARG_TRAIT

template<typename T, typename = void>
struct HasArgType : std::false_type {};

template<typename T>
struct HasArgType<T, std::void_t<decltype(ArgTraits<T>::type)>> : std::true_type {};

}
