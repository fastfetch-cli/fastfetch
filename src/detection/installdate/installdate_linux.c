#include "installdate.h"
#include "common/debug.h"
#include "common/io.h"

#include <sys/stat.h>

#if defined(STATX_BTIME) && !defined(__ANDROID__)
    #include <sys/syscall.h>
#endif

/*
 * Detection strategy (priority cascade):
 *
 * 1. statx() birth time of /etc/machine-id
 *    The most reliable signal: machine-id is generated once at install time
 *    (by systemd-machine-id-setup or equivalent) and never rewritten.
 *    statx() with STATX_BTIME retrieves the inode birth timestamp, which
 *    survives file copies and permission changes — unlike mtime or ctime.
 *
 * 2. mtime of /etc/machine-id
 *    Fallback for filesystems that do not support birth time (ext3, old XFS).
 *    mtime reflects the last write, which for machine-id is typically the
 *    initial generation at install time.
 *
 * 3. mtime of /var/log/installer (Debian/Ubuntu) or /root/anaconda-ks.cfg (RHEL/Fedora)
 *    Installer artifacts left by distro-specific installers. Less universal
 *    but useful when machine-id has been regenerated.
 */

#ifdef SYS_statx
static bool tryStatxBtime(const char* path, uint64_t* resultMs, const char** source)
{
    struct statx stx;
    if (syscall(SYS_statx, 0, path, 0, STATX_BTIME, &stx) == 0
        && (stx.stx_mask & STATX_BTIME)
        && stx.stx_btime.tv_sec > 685065600 /* 1991-09-17, birth of Linux */)
    {
        *resultMs = (uint64_t) stx.stx_btime.tv_sec * 1000 + (uint64_t) stx.stx_btime.tv_nsec / 1000000;
        *source = path;
        return true;
    }
    return false;
}
#endif

static bool tryMtime(const char* path, uint64_t* resultMs, const char** source)
{
    struct stat st;
    if (stat(path, &st) == 0 && st.st_mtime > 685065600)
    {
        *resultMs = (uint64_t) st.st_mtime * 1000;
        *source = path;
        return true;
    }
    return false;
}

const char* ffDetectInstallDate(FFInstallDateResult* result)
{
    static const char* candidates[] = {
        "/etc/machine-id",
        "/var/log/installer",
        "/root/anaconda-ks.cfg",
    };

    // Probe 1: statx birth time (best signal — inode creation timestamp)
#ifdef SYS_statx
    for (uint32_t i = 0; i < ARRAY_SIZE(candidates); ++i)
    {
        if (tryStatxBtime(candidates[i], &result->installTime, &result->source))
        {
            FF_DEBUG("Install date detected via statx btime of %s", result->source);
            return nullptr;
        }
    }
#endif

    // Probe 2: mtime fallback (for filesystems without birth time support)
    for (uint32_t i = 0; i < ARRAY_SIZE(candidates); ++i)
    {
        if (tryMtime(candidates[i], &result->installTime, &result->source))
        {
            FF_DEBUG("Install date detected via mtime of %s", result->source);
            return nullptr;
        }
    }

    FF_DEBUG("Install date: all probes failed");
    return "No install date could be determined";
}
