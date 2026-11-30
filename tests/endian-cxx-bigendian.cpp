#include <stdint.h>
#include <type_traits>

#undef __BYTE_ORDER__
#define __BYTE_ORDER__ __ORDER_BIG_ENDIAN__
#undef __BIG_ENDIAN__

#include "common/endian.h"

static_assert(ffReadBE(uint16_t{0x1122}) == 0x1122);
static_assert(ffReadBE(uint32_t{0x11223344}) == 0x11223344);
static_assert(ffReadBE(uint64_t{0x1122334455667788}) == 0x1122334455667788);
static_assert(ffReadLE(uint16_t{0x1122}) == 0x2211);
static_assert(ffReadLE(uint32_t{0x11223344}) == 0x44332211);
static_assert(ffReadLE(uint64_t{0x1122334455667788}) == 0x8877665544332211);

int main() {
    uint32_t value = 0x11223344;
    return FF_READ_LE(value++) == 0x44332211 && value == 0x11223345 ? 0 : 1;
}
