#include "common/FFlist.hpp"

#ifdef TEST_OVERALIGNED
struct alignas(alignof(max_align_t) * 2) Unsupported {
    int value;
};
#else
struct Unsupported {
    ~Unsupported() {}
};
#endif

ff::FFlist<Unsupported> invalid;
