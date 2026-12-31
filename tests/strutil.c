#include "common/strutil.h"
#include "common/textModifier.h"

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static void verify(bool expression, const char* expressionStr, int lineNo) {
    if (expression) {
        return;
    }

    fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] %s\n" FASTFETCH_TEXT_MODIFIER_RESET, lineNo, expressionStr);
    exit(1);
}

#define VERIFY(expression) verify((expression), #expression, __LINE__)

int main(void) {
    // The plain C string helpers. These have nothing to do with wcwidth, so they run in every build.
    {
        VERIFY(!ffStrSet(nullptr));
        VERIFY(!ffStrSet(""));
        VERIFY(!ffStrSet(" "));
        VERIFY(!ffStrSet("  \t \n"));
        VERIFY(ffStrSet("a"));
        VERIFY(ffStrSet(" a"));
        VERIFY(ffStrSet("a "));
        VERIFY(ffStrSet("\x80"));
        VERIFY(ffStrSet("\xff"));
    }

    {
        VERIFY(ffStrStartsWith("", ""));
        VERIFY(ffStrStartsWith("abc", ""));
        VERIFY(ffStrStartsWith("abc", "a"));
        VERIFY(ffStrStartsWith("abc", "abc"));
        VERIFY(!ffStrStartsWith("abc", "abcd")); // the needle is longer than the haystack
        VERIFY(!ffStrStartsWith("abc", "b"));
        VERIFY(!ffStrStartsWith("", "a"));
        VERIFY(!ffStrStartsWith("Abc", "abc"));

        VERIFY(ffStrStartsWithIgnCase("Abc", "abc"));
        VERIFY(ffStrStartsWithIgnCase("ABC", "abc"));
        VERIFY(ffStrStartsWithIgnCase("abc", ""));
        VERIFY(!ffStrStartsWithIgnCase("Abc", "abd"));
    }

    {
        VERIFY(ffStrEndsWith("", ""));
        VERIFY(ffStrEndsWith("abc", ""));
        VERIFY(ffStrEndsWith("abc", "c"));
        VERIFY(ffStrEndsWith("abc", "abc"));
        VERIFY(!ffStrEndsWith("abc", "abcd")); // the needle is longer than the haystack
        VERIFY(!ffStrEndsWith("abc", "b"));
        VERIFY(!ffStrEndsWith("", "a"));
        VERIFY(!ffStrEndsWith("abc", "Abc"));

        VERIFY(ffStrEndsWithIgnCase("abc", "BC"));
        VERIFY(ffStrEndsWithIgnCase("abc", ""));
        VERIFY(!ffStrEndsWithIgnCase("abc", "BD"));
    }

    {
        VERIFY(ffStrEquals("", ""));
        VERIFY(ffStrEquals("abc", "abc"));
        VERIFY(!ffStrEquals("abc", "abcd"));
        VERIFY(!ffStrEquals("abc", "ABC"));

        VERIFY(ffStrEqualsIgnCase("abc", "ABC"));
        VERIFY(ffStrEqualsIgnCase("", ""));
        VERIFY(!ffStrEqualsIgnCase("abc", "abd"));

        VERIFY(ffStrContains("abc", ""));
        VERIFY(ffStrContains("abc", "b"));
        VERIFY(ffStrContains("abc", "abc"));
        VERIFY(!ffStrContains("abc", "d"));

        VERIFY(ffStrContainsIgnCase("abc", "B"));
        VERIFY(!ffStrContainsIgnCase("abc", "D"));
        // `strcasestr` reports an empty needle as a match, but the `StrStrIA` it is aliased to on
        // Windows reports no match, so on Windows this disagrees with `ffStrContains`.
#ifndef _WIN32
        VERIFY(ffStrContainsIgnCase("abc", ""));
#endif

        VERIFY(ffStrContainsC("abc", 'b'));
        VERIFY(!ffStrContainsC("abc", 'd'));
        VERIFY(ffStrContainsC("abc", '\0')); // `strchr` reports the terminator as a match
    }

    {
        VERIFY(ffCharIsEnglishAlphabet('a'));
        VERIFY(ffCharIsEnglishAlphabet('z'));
        VERIFY(ffCharIsEnglishAlphabet('A'));
        VERIFY(ffCharIsEnglishAlphabet('Z'));
        VERIFY(!ffCharIsEnglishAlphabet('0'));
        VERIFY(!ffCharIsEnglishAlphabet('_'));
        VERIFY(!ffCharIsEnglishAlphabet(' '));

        VERIFY(ffCharIsDigit('0'));
        VERIFY(ffCharIsDigit('9'));
        VERIFY(!ffCharIsDigit('/')); // one below '0'
        VERIFY(!ffCharIsDigit(':')); // one above '9'
        VERIFY(!ffCharIsDigit('a'));

        VERIFY(ffCharIsHexDigit('0'));
        VERIFY(ffCharIsHexDigit('9'));
        VERIFY(ffCharIsHexDigit('a'));
        VERIFY(ffCharIsHexDigit('F'));
        VERIFY(!ffCharIsHexDigit('g'));
        VERIFY(!ffCharIsHexDigit('G'));
        VERIFY(!ffCharIsHexDigit('/'));
        VERIFY(!ffCharIsHexDigit('@'));
    }

    {
        VERIFY(ffHexCharToInt('0') == 0);
        VERIFY(ffHexCharToInt('9') == 9);
        VERIFY(ffHexCharToInt('a') == 10);
        VERIFY(ffHexCharToInt('f') == 15);
        VERIFY(ffHexCharToInt('A') == 10);
        VERIFY(ffHexCharToInt('F') == 15);
        VERIFY(ffHexCharToInt('g') == -1);
        VERIFY(ffHexCharToInt('G') == -1);
        VERIFY(ffHexCharToInt('/') == -1); // one below '0'
        VERIFY(ffHexCharToInt(':') == -1); // one above '9'
        VERIFY(ffHexCharToInt('@') == -1); // one below 'A'
        VERIFY(ffHexCharToInt('`') == -1); // one below 'a'
        VERIFY(ffHexCharToInt(' ') == -1);
    }

    // ffStrCopy never writes more than `dstBufSiz` bytes and always terminates. It returns a pointer
    // to the end of the copy, so consecutive calls can be chained.
    {
        char buffer[8];

        memset(buffer, 'X', sizeof(buffer));
        char* end = ffStrCopy(buffer, "abc", sizeof(buffer));
        VERIFY(ffStrEquals(buffer, "abc"));
        VERIFY(end == buffer + 3);

        memset(buffer, 'X', sizeof(buffer));
        end = ffStrCopy(buffer, "abcdef", sizeof(buffer));
        VERIFY(ffStrEquals(buffer, "abcdef"));
        VERIFY(end == buffer + 6);

        // Filling the buffer exactly still leaves room for the terminator
        char exact[4];
        memset(exact, 'X', sizeof(exact));
        end = ffStrCopy(exact, "abc", sizeof(exact));
        VERIFY(ffStrEquals(exact, "abc"));
        VERIFY(end == exact + 3);

        // One byte short: the copy is truncated to `dstBufSiz - 1` bytes
        char truncated[3];
        memset(truncated, 'X', sizeof(truncated));
        end = ffStrCopy(truncated, "abcdef", sizeof(truncated));
        VERIFY(ffStrEquals(truncated, "ab"));
        VERIFY(end == truncated + 2);

        // A one byte buffer holds nothing but the terminator
        char single[1];
        single[0] = 'X';
        end = ffStrCopy(single, "abc", sizeof(single));
        VERIFY(single[0] == '\0');
        VERIFY(end == single);

        // A zero sized buffer is left completely alone
        char untouched[1] = { 'X' };
        end = ffStrCopy(untouched, "abc", 0);
        VERIFY(untouched[0] == 'X');
        VERIFY(end == untouched);

        VERIFY(ffStrCopy(nullptr, "abc", 8) == nullptr);
    }

    // FF_STR stringifies its argument
    {
        VERIFY(ffStrEquals(FF_STR(1), "1"));
        VERIFY(ffStrEquals(FF_STR(123), "123"));
    }

    // Invalid UTF-8 scalar encodings fall back to one byte of width 1.
    // This check is independent of wcwidth, so it runs in every build.
    {
        const char* invalid[] = {
            "\xC0\x80",          // overlong U+0000
            "\xC1\xBF",          // overlong U+007F
            "\xE0\x9F\xBF",      // overlong U+07FF
            "\xF0\x8F\xBF\xBF",  // overlong U+FFFF
            "\xED\xA0\x80",      // surrogate U+D800
            "\xED\xBF\xBF",      // surrogate U+DFFF
            "\xF4\x90\x80\x80",  // above U+10FFFF
        };
        for (size_t i = 0; i < sizeof(invalid) / sizeof(invalid[0]); ++i) {
            uint8_t width = 0;
            uint8_t bytes = ffUtf8CharLenWidth(invalid[i], (uint32_t) strlen(invalid[i]), &width);
            VERIFY(bytes == 1);
            VERIFY(width == 1);
        }

        VERIFY(ffUtf8StrWidth("A\xC0\x80", 3) == 3);

        VERIFY(ffUtf8CharLenWidth("\xE0\xA0\x80", 3, nullptr) == 3); // U+0800
        VERIFY(ffUtf8CharLenWidth("\xF0\x90\x80\x80", 4, nullptr) == 4); // U+10000
        VERIFY(ffUtf8CharLenWidth("\xF4\x8F\xBF\xBF", 4, nullptr) == 4); // U+10FFFF
    }

    // Terminal safety: well-formed UTF-8 without C0, DEL or C1 controls. Also independent of wcwidth.
    {
        VERIFY(ffUtf8StrIsTerminalSafe("", 0, false));
        VERIFY(ffUtf8StrIsTerminalSafe("203.0.113.42 (Berlin, DE)", strlen("203.0.113.42 (Berlin, DE)"), false));
        VERIFY(ffUtf8StrIsTerminalSafe("+21\xC2\xB0" "C - Partly cloudy", strlen("+21\xC2\xB0" "C - Partly cloudy"), false));
        VERIFY(ffUtf8StrIsTerminalSafe("\xE6\x96\x87" "\xF0\x9F\x98\x80" "\xEF\xB8\x8F", strlen("\xE6\x96\x87" "\xF0\x9F\x98\x80" "\xEF\xB8\x8F"), false)); // 文😀︎
        VERIFY(ffUtf8StrIsTerminalSafe("\xCC\x81", 2, false)); // combining mark (zero display width, but safe)

        #define UNSAFE_INPUT(literal) { literal, (uint32_t) (sizeof(literal) - 1) }
        const struct { const char* str; uint32_t length; } unsafe[] = {
            UNSAFE_INPUT("\x1B[31m"),          // ESC / CSI
            UNSAFE_INPUT("\x07"),              // BEL
            UNSAFE_INPUT("\x00"),              // NUL
            UNSAFE_INPUT("A\x00" "B"),         // embedded NUL
            UNSAFE_INPUT("\x7F"),              // DEL
            UNSAFE_INPUT("\xC2\x9B" "31m"),    // C1 CSI (U+009B)
            UNSAFE_INPUT("\xC2\x80"),          // C1 (U+0080)
            UNSAFE_INPUT("\xC2\x9F"),          // C1 (U+009F)
            UNSAFE_INPUT("\xC0\x80"),          // overlong U+0000
            UNSAFE_INPUT("\xED\xA0\x80"),      // surrogate U+D800
            UNSAFE_INPUT("\xF4\x90\x80\x80"),  // above U+10FFFF
            UNSAFE_INPUT("\xE6\x96"),          // incomplete sequence
            UNSAFE_INPUT("\x80"),              // stray continuation byte
            UNSAFE_INPUT("\xFF"),              // invalid lead byte
        };
        #undef UNSAFE_INPUT
        for (size_t i = 0; i < sizeof(unsafe) / sizeof(unsafe[0]); ++i) {
            VERIFY(!ffUtf8StrIsTerminalSafe(unsafe[i].str, unsafe[i].length, false));
            // Index 0 is a plain SGR color sequence, which allowSgr=true intentionally allows.
            if (i != 0) {
                VERIFY(!ffUtf8StrIsTerminalSafe(unsafe[i].str, unsafe[i].length, true));
            }
        }
    }

    // allowSgr=true additionally allows ANSI SGR sequences (colors/attributes) and ordinary emoji,
    // but still rejects every other escape sequence.
    {
        const char* colored[] = {
            "\x1B[31m",                                     // simple foreground color
            "\x1B[0m",                                      // reset
            "\x1B[m",                                       // implicit reset
            "\x1B[1;38;5;208m",                             // bold + 256-color
            ("\x1B[38;2;255;128;0m+21\xC2\xB0" "C\x1B[0m"), // truecolor temperature
            "\x1B[32m\xF0\x9F\x8C\xA4\xF0\x9F\x98\x80\x1B[0m", // colored emoji
        };
        for (size_t i = 0; i < sizeof(colored) / sizeof(colored[0]); ++i) {
            VERIFY(ffUtf8StrIsTerminalSafe(colored[i], (uint32_t) strlen(colored[i]), true));
        }

        VERIFY(!ffUtf8StrIsTerminalSafe("\x1B[31m", 5, false));
        VERIFY(ffUtf8StrIsTerminalSafe("\x1B[31m", 5, true));

        #define UNSAFE_COLOR_INPUT(literal) { literal, (uint32_t) (sizeof(literal) - 1) }
        const struct { const char* str; uint32_t length; } unsafeColored[] = {
            UNSAFE_COLOR_INPUT("\x1B[2J"),                 // erase display
            UNSAFE_COLOR_INPUT("\x1B[H"),                  // cursor home
            UNSAFE_COLOR_INPUT("\x1B[?25l"),               // hide cursor
            UNSAFE_COLOR_INPUT("\x1B]0;title\x07"),        // OSC window title
            UNSAFE_COLOR_INPUT("\x1B]52;c;YQ==\x07"),      // OSC 52 clipboard
            UNSAFE_COLOR_INPUT("\x1B[31"),                 // truncated SGR
            UNSAFE_COLOR_INPUT("\x1B[31;1K"),              // CSI with non-SGR final byte
            UNSAFE_COLOR_INPUT("\xC2\x9B" "31m"),          // C1 CSI
        };
        #undef UNSAFE_COLOR_INPUT
        for (size_t i = 0; i < sizeof(unsafeColored) / sizeof(unsafeColored[0]); ++i) {
            VERIFY(!ffUtf8StrIsTerminalSafe(unsafeColored[i].str, unsafeColored[i].length, true));
        }
    }

    #if FF_ENABLE_WCWIDTH
    {
        uint8_t width = 255;
        uint8_t bytes = ffUtf8CharLenWidth("", 0, &width);
        VERIFY(bytes == 0);
        VERIFY(width == 0);
    }

    {
        uint8_t width = 0;
        uint8_t bytes = ffUtf8CharLenWidth("A", 1, &width);
        VERIFY(bytes == 1);
        VERIFY(width == 1);
    }

    {
        const char* ch = "\xE6\x96\x87"; // 文 U+6587
        uint8_t width = 0;
        uint8_t bytes = ffUtf8CharLenWidth(ch, 3, &width);
        VERIFY(bytes == 3);
        VERIFY(width == 2);
    }

    {
        const char* combining = "\xCC\x81"; // ◌́ U+0301
        uint8_t width = 0;
        uint8_t bytes = ffUtf8CharLenWidth(combining, 2, &width);
        VERIFY(bytes == 2);
        VERIFY(width == 0); // Should be 1 since there's no base character
    }

    {
        uint8_t width = 0;
        uint8_t bytes = ffUtf8CharLenWidth("\xE6\x96\x87", 1, &width); // truncated
        VERIFY(bytes == 1);
        VERIFY(width == 1);
    }

    {
        uint8_t width = 0;
        uint8_t bytes = ffUtf8CharLenWidth("\xE6"
                                           "A",
            2,
            &width); // invalid continuation
        VERIFY(bytes == 1);
        VERIFY(width == 1);
    }

    {
        VERIFY(ffUtf8StrWidth("abc", 3) == 3);
    }

    {
        const char* mixed = "A"
                            "\xE6\x96\x87" // 文 U+6587
                            "B";
        VERIFY(ffUtf8StrWidth(mixed, 5) == 4);
    }

    {
        const char* combining = "A\xCC\x81"; // Á
        VERIFY(ffUtf8StrWidth(combining, 3) == 1);
    }

    {
        VERIFY(ffUtf8StrWidth("\xE6"
                              "A",
                   2) == 2);
    }

    {
        VERIFY(ffUtf8StrWidth("", 0) == 0);
        VERIFY(ffUtf8StrWidth("A\0B", 3) == 1);
    }

    {
        const char* emoji = "\xF0\x9F\x98\x80"; // U+1F600 😀
        uint8_t width = 0;
        uint8_t bytes = ffUtf8CharLenWidth(emoji, 4, &width);
        VERIFY(bytes == 4);
        VERIFY(width == 2);
    }

    puts("\033[32mAll tests passed!" FASTFETCH_TEXT_MODIFIER_RESET);
    #else
    puts("\033[33mwcwidth tests skipped because wcwidth support is disabled." FASTFETCH_TEXT_MODIFIER_RESET);
    #endif
    return 0;
}
