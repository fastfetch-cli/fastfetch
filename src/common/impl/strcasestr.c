#include "common/strcasestr.h"
#include <string.h>
#include <strings.h>

char* strcasestr(const char* haystack, const char* needle) {
    size_t needleLen = strlen(needle);
    if (needleLen == 0) {
        return (char*) haystack;
    }

    for (; *haystack; ++haystack) {
        if (strncasecmp(haystack, needle, needleLen) == 0) {
            return (char*) haystack;
        }
    }

    return nullptr;
}
