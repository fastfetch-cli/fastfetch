#include "common/path.h"
#include "common/textModifier.h"

#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

static void verify(const char* pathEnv, const char* name, const char* expected, int lineNo) {
    (void) (pathEnv ? setenv("PATH", pathEnv, 1) : unsetenv("PATH"));
    FF_STRBUF_AUTO_DESTROY result = ffStrbufCreate();
    const char* err = ffFindExecutableInPath(name, &result);
    if (expected ? (err || !ffStrbufEqualS(&result, expected)) : (!err || result.length != 0)) {
        fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] PATH=%s name=\"%s\": expected %s, got err=\"%s\" result=\"%s\"\n" FASTFETCH_TEXT_MODIFIER_RESET, lineNo, pathEnv ? pathEnv : "(unset)", name, expected ? expected : "(not found)", err ? err : "(none)", result.chars);
        exit(1);
    }
}

#define VERIFY(pathEnv, name, expected) verify((pathEnv), (name), (expected), __LINE__)

int main(void) {
    VERIFY(nullptr, "sh", nullptr);
    VERIFY("", "sh", nullptr);
    VERIFY("/", "bin", nullptr);
    VERIFY("/bin", "", nullptr);
    VERIFY("/fastfetch-nonexistent:/bin", "sh", "/bin/sh");
    VERIFY("/bin/", "sh", "/bin/sh");
    VERIFY(nullptr, "/bin/sh", "/bin/sh");
    VERIFY("/bin", "/bin", nullptr);
    VERIFY("/bin", "/dev/null", nullptr);
    if (chdir("/") != 0) {
        perror("chdir");
        return 1;
    }
    VERIFY(nullptr, "./bin/sh", "./bin/sh");
    VERIFY("/bin", "./bin/sh", "./bin/sh");
    puts("\033[32mAll tests passed!" FASTFETCH_TEXT_MODIFIER_RESET);
}
