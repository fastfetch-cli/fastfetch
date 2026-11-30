#pragma once

extern "C" {
#include "common/windows/registry.h"
}

#include "common/argType.hpp"

namespace ff::detail {

template<typename T, bool = HasArgType<T>::value>
struct IsRegistryType : std::false_type {};

template<typename T>
struct IsRegistryType<T, true> : std::bool_constant<ArgTraits<T>::type != FF_ARG_TYPE_INT> {};

}

template<typename T, std::enable_if_t<
    !std::is_const_v<T> && !std::is_volatile_v<T> && ff::detail::IsRegistryType<T>::value, int> = 0>
FFRegValueArg ffRegArg(T& value, const wchar_t* name) noexcept {
    return {ff::detail::ArgTraits<T>::type, &value, name};
}
