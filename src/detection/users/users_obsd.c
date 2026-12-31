#include "fastfetch.h"
#include "users.h"
#include "common/debug.h"
#include "common/io.h"

#include <errno.h>
#include <string.h>

#include <utmp.h>

const char* ffDetectUsers([[maybe_unused]] FFUsersOptions* options, FFlist* users) {
    FF_AUTO_CLOSE_FILE FILE* fp = fopen(_PATH_UTMP, "r");
    if (!fp) {
        FF_DEBUG("fopen(\"%s\", \"r\") failed: %s", _PATH_UTMP, strerror(errno));
        return "fopen(_PATH_UTMP, r) failed";
    }

    struct utmp n;
next:
    while (fread(&n, sizeof(n), 1, fp) == 1) {
        if (!n.ut_name[0]) {
            continue;
        }

        // utmp string fields are not NUL-terminated if they are full
        uint32_t nameLen = (uint32_t) strnlen(n.ut_name, sizeof(n.ut_name));
        uint32_t hostLen = (uint32_t) strnlen(n.ut_host, sizeof(n.ut_host));
        uint32_t lineLen = (uint32_t) strnlen(n.ut_line, sizeof(n.ut_line));

        if (options->myselfOnly && !ffStrbufEqualNS(&instance.state.platform.userName, nameLen, n.ut_name)) {
            continue;
        }

        FF_LIST_FOR_EACH (FFUserResult, user, *users) {
            if (ffStrbufEqualNS(&user->name, nameLen, n.ut_name)) {
                goto next;
            }
        }

        FFUserResult* user = FF_LIST_ADD(FFUserResult, *users);
        ffStrbufInitNS(&user->name, nameLen, n.ut_name);
        ffStrbufInitNS(&user->hostName, hostLen, n.ut_host);
        ffStrbufInitNS(&user->sessionName, lineLen, n.ut_line);
        ffStrbufInit(&user->clientIp);
        user->loginTime = (uint64_t) n.ut_time * 1000;
    }

    return nullptr;
}
