#include "common/init.h"
#include "common/processing.h"
#include "detection/terminalshell/terminalshell.h"

#include <stdio.h>

#ifdef __NetBSD__
    #include <sys/param.h>
#endif

int main(void) {
    ffInitInstance();
    FF_STRBUF_AUTO_DESTROY exe = ffStrbufCreateS("/bin/sh");
    FF_STRBUF_AUTO_DESTROY actual = ffStrbufCreate();
    bool detected = fftsGetShellVersion(&exe, "sh", &actual);

#if defined(__NetBSD__) && __NetBSD_Version__ >= 1100000000
    FF_STRBUF_AUTO_DESTROY expected = ffStrbufCreate();
    const char* error = ffProcessAppendStdOut(&expected, (char* const[]){ exe.chars, "-c", "printf '%s\\n' \"${NETBSD_SHELL%% *}\"", nullptr });
    if (error || expected.length == 0 || !detected || !ffStrbufEqual(&actual, &expected)) {
        fprintf(stderr, "Expected NetBSD sh version '%s', got '%s'\n", expected.chars, actual.chars);
        return 1;
    }
#else
    if (detected || actual.length != 0) {
        fprintf(stderr, "Unexpected version for /bin/sh: '%s'\n", actual.chars);
        return 1;
    }
#endif

    ffStrbufSetS(&exe, "/nonexistent/sh");
    ffStrbufClear(&actual);
    if (fftsGetShellVersion(&exe, "sh", &actual) || actual.length != 0) {
        fprintf(stderr, "Unexpected version for a non-system sh\n");
        return 1;
    }

    ffDestroyInstance();
    return 0;
}
