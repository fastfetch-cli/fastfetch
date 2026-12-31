#include "common/size.h"

#include <inttypes.h>
#include <math.h>

static void appendNum(FFstrbuf* result, uint64_t bytes, uint32_t base, const char** prefixes) {
    const FFOptionsDisplay* options = &instance.config.display;
    double size = (double) bytes;
    uint8_t counter = 0;

    while (size >= base && counter < options->sizeMaxPrefix && prefixes[counter + 1]) {
        size /= base;
        counter++;
    }

    // A value just below `base` can round up to it when printed, e.g. 1048575 bytes is 1023.999 KiB
    // and would show up as `1024.00 KiB` instead of `1.00 MiB`. Move up one more prefix when that
    // happens. A plain byte count is printed as an integer and never rounds.
    if (counter > 0 && counter < options->sizeMaxPrefix && prefixes[counter + 1]) {
        // Don't use pow(10, n): with -ffast-math it may return e.g. 100.00000000000004,
        // making the rounded value fall just below `base * scale`.
        static const double powersOfTen[] = { 1, 10, 100, 1000, 10000, 100000, 1000000, 10000000, 100000000, 1000000000 };
        double scale = powersOfTen[options->sizeNdigits];
        if (round(size * scale) >= base * scale) {
            size /= base;
            counter++;
        }
    }

    if (counter == 0) {
        ffStrbufAppendUInt(result, bytes);
    } else {
        ffStrbufAppendDouble(result, size, (int8_t) options->sizeNdigits, true);
    }
    if (options->sizeSpaceBeforeUnit != FF_SPACE_BEFORE_UNIT_NEVER) {
        ffStrbufAppendC(result, ' ');
    }
    ffStrbufAppendS(result, prefixes[counter]);
}

void ffSizeAppendNum(uint64_t bytes, FFstrbuf* result) {
    const FFOptionsDisplay* options = &instance.config.display;
    switch (options->sizeBinaryPrefix) {
        case FF_SIZE_BINARY_PREFIX_TYPE_IEC:
            appendNum(result, bytes, 1024, (const char*[]) { "B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB", "ZiB", "YiB", nullptr });
            break;
        case FF_SIZE_BINARY_PREFIX_TYPE_SI:
            appendNum(result, bytes, 1000, (const char*[]) { "B", "kB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB", nullptr });
            break;
        case FF_SIZE_BINARY_PREFIX_TYPE_JEDEC:
            appendNum(result, bytes, 1024, (const char*[]) { "B", "KB", "MB", "GB", "TB", nullptr });
            break;
        default:
            appendNum(result, bytes, 1024, (const char*[]) { "B", nullptr });
            break;
    }
}
