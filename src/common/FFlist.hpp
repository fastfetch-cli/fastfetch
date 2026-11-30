#pragma once

extern "C" {
#include "common/FFlist.h"
#include "common/mallocHelper.h"
}

#include <limits.h>
#include <new>
#include <stddef.h>
#include <type_traits>

namespace ff {

// Elements and their resources remain the caller's responsibility.
template<typename T>
struct FFlist {
    static_assert(std::is_same_v<T, std::remove_cv_t<T>> &&
                  std::is_trivially_default_constructible_v<T> &&
                  std::is_trivially_copy_constructible_v<T> &&
                  std::is_trivially_copy_assignable_v<T> &&
                  std::is_trivially_destructible_v<T> &&
                  alignof(T) <= alignof(max_align_t),
                  "FFlist requires an unqualified, trivially managed, normally aligned element");
    T* data;
    uint32_t length;
    uint32_t capacity;

    void init() noexcept {
        data = nullptr;
        length = 0;
        capacity = 0;
    }

    void initMove(FFlist& src) noexcept {
        assert(this != &src);
        *this = src;
        src.init();
    }

    void destroy() noexcept {
        free(data);
        init();
    }

    void clear() noexcept {
        length = 0;
    }

    [[nodiscard]] bool reserve(uint32_t newCapacity) noexcept {
        if (newCapacity <= capacity)
            return true;
        if ((size_t) newCapacity > (size_t) PTRDIFF_MAX / sizeof(T))
            return false;

        FF_AUTO_FREE void* storage = malloc((size_t) newCapacity * sizeof(T));
        if (!storage)
            return false;

        // The non-allocating placement array new has no array overhead (CWG 2382).
        T* newData = ::new (storage) T[newCapacity];
        if (length)
            memcpy(newData, data, (size_t) length * sizeof(T));
        free(data);
        data = newData;
        capacity = newCapacity;
        storage = nullptr;
        return true;
    }

    [[nodiscard]] T* get(uint32_t index) noexcept {
        assert(index < capacity);
        return data + index;
    }

    [[nodiscard]] const T* get(uint32_t index) const noexcept {
        assert(index < capacity);
        return data + index;
    }

    [[nodiscard]] T* add() noexcept {
        if (length == capacity) {
            if (capacity == UINT32_MAX)
                return nullptr;
            uint32_t newCapacity = capacity == 0 ? FF_LIST_DEFAULT_ALLOC
                : capacity > UINT32_MAX / 2 ? UINT32_MAX : capacity * 2;
            if (!reserve(newCapacity))
                return nullptr;
        }
        return &data[length++];
    }

    [[nodiscard]] bool insertAt(uint32_t index, const T& value) noexcept {
        assert(index <= length);
        T copy = value;
        if (!add())
            return false;
        memmove(data + index + 1, data + index, (size_t) (length - index - 1) * sizeof(T));
        data[index] = copy;
        return true;
    }

    void removeAt(uint32_t index) noexcept {
        assert(index < length);
        memmove(data + index, data + index + 1, (size_t) (length - index - 1) * sizeof(T));
        --length;
    }

    // The output must not alias the list storage.
    [[nodiscard]] bool shift(T& result) noexcept {
        if (!length)
            return false;
        result = data[0];
        removeAt(0);
        return true;
    }

    [[nodiscard]] bool pop(T& result) noexcept {
        if (!length)
            return false;
        result = data[--length];
        return true;
    }

    template<typename Equal>
    [[nodiscard]] uint32_t firstIndexComp(const T& value, Equal equal) const {
        for (uint32_t i = 0; i < length; ++i)
            if (equal(&data[i], &value))
                return i;
        return length;
    }

    template<typename Equal>
    [[nodiscard]] bool contains(const T& value, Equal equal) const {
        return firstIndexComp(value, equal) != length;
    }

    template<typename Compare>
    void sort(Compare compare) {
        for (uint32_t i = length / 2; i > 0; --i)
            siftDown(i - 1, length, compare);
        for (uint32_t i = length; i > 1; --i) {
            T tmp = data[0];
            data[0] = data[i - 1];
            data[i - 1] = tmp;
            siftDown(0, i - 1, compare);
        }
    }

private:
    template<typename Compare>
    void siftDown(uint32_t root, uint32_t count, Compare& compare) {
        for (;;) {
            uint64_t child = (uint64_t) root * 2 + 1;
            if (child >= count)
                return;
            uint32_t larger = (uint32_t) child;
            if (child + 1 < count && compare(&data[larger], &data[larger + 1]) < 0)
                ++larger;
            if (compare(&data[root], &data[larger]) >= 0)
                return;
            T tmp = data[root];
            data[root] = data[larger];
            data[larger] = tmp;
            root = larger;
        }
    }
};

}
