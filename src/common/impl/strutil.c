#include "common/strutil.h"
#include "common/wcwidth.h"

// Decodes one UTF-8 codepoint. Returns the number of bytes consumed, or 0 for an invalid or
// incomplete sequence (including overlong encodings, UTF-16 surrogates and values above U+10FFFF).
static uint8_t utf8DecodeCodePoint(const char* str, uint32_t length, uint32_t* codepoint) {
    unsigned char first = (unsigned char) *str;
    if (__builtin_expect(first < 0x80, true)) {
        *codepoint = first;
        return 1;
    }

    uint8_t bytes;
    if ((first & 0xE0) == 0xC0) {
        bytes = 2;
    } else if ((first & 0xF0) == 0xE0) {
        bytes = 3;
    } else if ((first & 0xF8) == 0xF0) {
        bytes = 4;
    } else {
        return 0;
    }

    if (length < bytes) {
        return 0;
    }

    for (uint8_t i = 1; i < bytes; ++i) {
        unsigned char continuation = (unsigned char) str[i];
        if (continuation == '\0' || (continuation & 0xC0) != 0x80) {
            return 0;
        }
    }

    uint32_t ucs = (uint32_t) (first & ((1U << (8 - bytes)) - 1));
    for (uint8_t i = 1; i < bytes; ++i) {
        ucs <<= 6;
        ucs |= (uint32_t) ((unsigned char) str[i] & 0x3F);
    }

    if (__builtin_expect(
        (bytes == 2 && ucs < 0x80) ||
        (bytes == 3 && ucs < 0x800) ||
        (bytes == 4 && ucs < 0x10000) ||
        (ucs >= 0xD800 && ucs <= 0xDFFF) || ucs > 0x10FFFF,
        false))
    {
        return 0;
    }

    *codepoint = ucs;
    return bytes;
}

uint8_t ffUtf8CharLenWidth(const char* str, uint32_t length, uint8_t* width) {
    if (__builtin_expect(length == 0 || *str == '\0', false)) {
        if (width) {
            *width = 0;
        }
        return 0;
    }

    uint32_t codepoint = 0;
    uint8_t bytes = utf8DecodeCodePoint(str, length, &codepoint);
    if (__builtin_expect(bytes == 0, false)) {
        if (width) {
            *width = 1;
        }
        return 1;
    }

    if (width) {
        int wcWidth = mk_wcwidth(codepoint);
        *width = (uint8_t) (wcWidth < 0 ? 0 : wcWidth);
    }
    return bytes;
}

bool ffUtf8StrIsTerminalSafe(const char* str, uint32_t length, bool allowSgr) {
    while (length > 0) {
        if (allowSgr && *str == '\x1B' && length >= 3 && str[1] == '[') {
            uint32_t i = 2;
            while (i < length && (ffCharIsDigit(str[i]) || str[i] == ';')) {
                ++i;
            }
            if (i < length && str[i] == 'm') {
                str += i + 1;
                length -= i + 1;
                continue;
            }
        }

        uint32_t codepoint = 0;
        uint8_t bytes = utf8DecodeCodePoint(str, length, &codepoint);
        if (bytes == 0 || codepoint < 0x20 || (codepoint >= 0x7F && codepoint <= 0x9F)) {
            return false;
        }
        str += bytes;
        length -= bytes;
    }
    return true;
}

uint32_t ffUtf8StrWidth(const char* str, uint32_t length) {
    uint32_t result = 0;
    const char* ptr = str;

    while (length > 0 && *ptr != '\0') {
        uint8_t width = 0;
        uint8_t bytes = ffUtf8CharLenWidth(ptr, length, &width);
        if (__builtin_expect(bytes == 0, false)) {
            break;
        }

        result += width;
        ptr += bytes;
        length -= bytes;
    }

    return result > 0 ? result : (uint32_t) (ptr - str);
}
