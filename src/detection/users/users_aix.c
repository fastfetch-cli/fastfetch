#include "fastfetch.h"
#include "users.h"

#include <utmp.h>

const char* ffDetectUsers(FFUsersOptions* options, FFlist* users) {
    // getutxent() fails with EFAULT in 64-bit processes (AIX 7.3), so use the utmp API
    struct utmp* n;
    setutent();

next:
    while ((n = getutent()) != nullptr) {
        if (n->ut_type != USER_PROCESS) {
            continue;
        }

        // utmp string fields are not NUL-terminated if they are full
        uint32_t userLen = (uint32_t) strnlen(n->ut_user, sizeof(n->ut_user));
        uint32_t hostLen = (uint32_t) strnlen(n->ut_host, sizeof(n->ut_host));
        uint32_t lineLen = (uint32_t) strnlen(n->ut_line, sizeof(n->ut_line));

        if (options->myselfOnly && !ffStrbufEqualNS(&instance.state.platform.userName, userLen, n->ut_user)) {
            continue;
        }

        uint64_t loginTime = (uint64_t) n->ut_time * 1000;

        FF_LIST_FOR_EACH (FFUserResult, user, *users) {
            if (ffStrbufEqualNS(&user->name, userLen, n->ut_user)) {
                if (loginTime > user->loginTime) {
                    ffStrbufSetNS(&user->hostName, hostLen, n->ut_host);
                    ffStrbufSetNS(&user->sessionName, lineLen, n->ut_line);
                    user->loginTime = loginTime;
                }
                goto next;
            }
        }

        FFUserResult* user = FF_LIST_ADD(FFUserResult, *users);
        ffStrbufInitNS(&user->name, userLen, n->ut_user);
        ffStrbufInitNS(&user->hostName, hostLen, n->ut_host);
        ffStrbufInitNS(&user->sessionName, lineLen, n->ut_line);
        ffStrbufInit(&user->clientIp);
        user->loginTime = loginTime;
    }

    endutent();

    return nullptr;
}
