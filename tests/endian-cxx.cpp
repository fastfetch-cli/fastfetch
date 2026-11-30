extern "C" {
#include "common/endian.h"
}

#include <stdio.h>
#include <utility>

template<typename T, typename = void>
struct CanRead : std::false_type {};
template<typename T>
struct CanRead<T, std::void_t<decltype(ffReadLE(std::declval<T>())), decltype(ffReadBE(std::declval<T>()))>> : std::true_type {};

static_assert(CanRead<uint16_t>::value && CanRead<uint32_t>::value && CanRead<uint64_t>::value);
static_assert(!CanRead<int16_t>::value && !CanRead<uint8_t>::value && !CanRead<float>::value);
static_assert(std::is_same_v<decltype(ffReadLE(uint16_t{})), uint16_t>);
static_assert(std::is_same_v<decltype(ffReadBE(uint32_t{})), uint32_t>);
static_assert(std::is_same_v<decltype(ffReadLE(uint64_t{})), uint64_t>);
static_assert(ffReadLE(uint32_t{0x0F0F0F0F}) == 0x0F0F0F0F);
static_assert(ffReadBE(uint16_t{0x0F0F}) == 0x0F0F);

#if (defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__) || (defined(__BIG_ENDIAN__) && __BIG_ENDIAN__)
static_assert(ffReadLE(uint16_t{0x1122}) == 0x2211);
static_assert(ffReadLE(uint32_t{0x11223344}) == 0x44332211);
static_assert(ffReadLE(uint64_t{0x1122334455667788}) == 0x8877665544332211);
static_assert(ffReadBE(uint16_t{0x1122}) == 0x1122);
static_assert(ffReadBE(uint32_t{0x11223344}) == 0x11223344);
static_assert(ffReadBE(uint64_t{0x1122334455667788}) == 0x1122334455667788);
#else
static_assert(ffReadBE(uint16_t{0x1122}) == 0x2211);
static_assert(ffReadBE(uint32_t{0x11223344}) == 0x44332211);
static_assert(ffReadBE(uint64_t{0x1122334455667788}) == 0x8877665544332211);
static_assert(ffReadLE(uint16_t{0x1122}) == 0x1122);
static_assert(ffReadLE(uint32_t{0x11223344}) == 0x11223344);
static_assert(ffReadLE(uint64_t{0x1122334455667788}) == 0x1122334455667788);
#endif

int main() {
    uint16_t le = 0x1122;
    uint32_t be = 0x11223344;
    uint16_t expectedLE = ffReadLE(le);
    uint32_t expectedBE = ffReadBE(be);
    if (FF_READ_LE(le++) != expectedLE || le != 0x1123 ||
        FF_READ_BE(be++) != expectedBE || be != 0x11223345) {
        fputs("endian conversion evaluated an argument more than once\n", stderr);
        return 1;
    }
    return 0;
}
