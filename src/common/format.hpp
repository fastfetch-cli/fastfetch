#pragma once

extern "C" {
#include "common/format.h"
}

#include "common/argType.hpp"
#include "common/FFlist.hpp"

// Borrowed snapshot: the source list and its elements must remain alive and
// unchanged until every FFformatarg made from this view has been consumed.
class FFFormatListView {
public:
    explicit FFFormatListView(const ff::FFlist<FFstrbuf>& list) noexcept
        : view{reinterpret_cast<uint8_t*>(list.data), list.length, list.capacity} {}
    FFFormatListView(ff::FFlist<FFstrbuf>&&) = delete;
    FFFormatListView(const ff::FFlist<FFstrbuf>&&) = delete;
    FFFormatListView(const FFFormatListView&) = delete;
    FFFormatListView& operator=(const FFFormatListView&) = delete;

    friend FFformatarg ffFormatArg(const FFFormatListView& list, const char* name) noexcept {
        return {FF_ARG_TYPE_LIST, &list.view, name};
    }

private:
    FFlist view;
};

FFformatarg ffFormatArg(FFFormatListView&&, const char*) = delete;
FFformatarg ffFormatArg(const FFFormatListView&&, const char*) = delete;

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
