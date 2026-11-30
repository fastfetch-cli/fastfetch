#include "common/FFlist.hpp"

extern "C" {
#include "common/FFstrbuf.h"
}

#include <stdio.h>

#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "line %d: %s\n", __LINE__, #expr); return 1; } } while (0)

static bool equal(const uint32_t* a, const uint32_t* b) {
    return *a == *b;
}

static int compare(const uint32_t* a, const uint32_t* b) {
    return (*a > *b) - (*a < *b);
}

int main() {
    static_assert(std::is_trivially_copyable_v<ff::FFlist<uint32_t>>);
    static_assert(std::is_standard_layout_v<ff::FFlist<uint32_t>>);
    ff::FFlist<uint32_t> list;
    list.init();
    uint32_t result = 42;
    list.sort(compare);
    CHECK(list.reserve(0) && !list.data);
    CHECK(!list.pop(result) && result == 42);
    CHECK(!list.shift(result) && result == 42);

    for (uint32_t i = 0; i < FF_LIST_DEFAULT_ALLOC; ++i) {
        uint32_t* value = list.add();
        CHECK(value);
        *value = FF_LIST_DEFAULT_ALLOC - i;
    }
    CHECK(list.insertAt(0, list.data[2]));
    CHECK(list.length == FF_LIST_DEFAULT_ALLOC + 1);
    CHECK(list.data[0] == FF_LIST_DEFAULT_ALLOC - 2 && list.data[3] == list.data[0]);
    CHECK(list.contains(result = 7, equal));
    CHECK(list.firstIndexComp(result, equal) == 10);
    CHECK(!list.contains(result = 99, equal));
    CHECK(list.firstIndexComp(result, equal) == list.length);

    list.sort(compare);
    for (uint32_t i = 1; i < list.length; ++i)
        CHECK(list.data[i - 1] <= list.data[i]);

    CHECK(list.shift(result) && result == 1);
    CHECK(list.pop(result) && result == FF_LIST_DEFAULT_ALLOC);
    list.removeAt(0);
    CHECK(list.data[0] == 3);

    const auto& constList = list;
    static_assert(std::is_same_v<decltype(constList.get(0)), const uint32_t*>);
    CHECK(*constList.get(0) == 3);

    ff::FFlist<uint32_t> moved;
    moved.initMove(list);
    CHECK(!list.data && !list.length && !list.capacity);
    CHECK(moved.length == FF_LIST_DEFAULT_ALLOC - 2);
    moved.clear();
    CHECK(moved.length == 0 && moved.capacity >= FF_LIST_DEFAULT_ALLOC);
    moved.destroy();
    CHECK(!moved.data && !moved.length && !moved.capacity);
    moved.destroy();

    ff::FFlist<FFstrbuf> strings;
    strings.init();
    FFstrbuf* text = strings.add();
    CHECK(text);
    ffStrbufInitS(text, "hello");
    CHECK(ffStrbufEqualS(strings.get(0), "hello"));
    ffStrbufDestroy(text);
    strings.destroy();
    return 0;
}
