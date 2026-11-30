#pragma once

extern "C" {
#include "common/format.h"
}

#include "common/argType.hpp"

template<typename T, std::enable_if_t<
    std::is_same_v<std::decay_t<T>, char*> || std::is_same_v<std::decay_t<T>, const char*>, int> = 0>
FFformatarg ffFormatArg(T&& value, const char* name) noexcept {
    return {FF_ARG_TYPE_STRING, value, name};
}

template<typename T, std::enable_if_t<
    !std::is_volatile_v<T> && ff::detail::HasArgType<std::remove_const_t<T>>::value, int> = 0>
FFformatarg ffFormatArg(T& value, const char* name) noexcept {
    return {ff::detail::ArgTraits<std::remove_const_t<T>>::type, &value, name};
}
