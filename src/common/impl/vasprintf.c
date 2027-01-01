#include "common/vasprintf.h"
#include <stdio.h>
#include <stdlib.h>

int vasprintf(char** strp, const char* format, va_list arguments) {
    va_list copy;
    va_copy(copy, arguments);
    int len = vsnprintf(nullptr, 0, format, copy);
    va_end(copy);

    if (len < 0) {
        *strp = nullptr;
        return -1;
    }

    char* buffer = (char*) malloc((size_t) len + 1);
    if (buffer == nullptr) {
        *strp = nullptr;
        return -1;
    }

    len = vsnprintf(buffer, (size_t) len + 1, format, arguments);
    if (len < 0) {
        free(buffer);
        *strp = nullptr;
        return -1;
    }

    *strp = buffer;
    return len;
}
