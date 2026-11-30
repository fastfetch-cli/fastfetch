#include <stdio.h>
#include <stdlib.h>

extern "C" [[noreturn]] void __cxa_pure_virtual(void) {
    fputs("fastfetch: pure virtual method called\n", stderr);
    abort();
}
