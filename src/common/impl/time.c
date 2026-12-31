#include "common/time.h"

#include <stdio.h>

char ffTimeInternalBuffer[64]; // Reduce memory usage and prevent redundant allocations

#ifdef _WIN32
    #pragma GCC diagnostic push
    #pragma GCC diagnostic ignored "-Wformat"
#endif

const char* ffTimeToFullStr(uint64_t msec) {
    if (msec == 0) {
        return "";
    }
    time_t tsec = (time_t) (msec / 1000);
    const struct tm* tm = localtime(&tsec);

    uint32_t len = 0;
    len += (uint32_t) strftime(ffTimeInternalBuffer, ARRAY_SIZE(ffTimeInternalBuffer) - len, "%FT%T", tm);
    len += (uint32_t) snprintf(ffTimeInternalBuffer + len, ARRAY_SIZE(ffTimeInternalBuffer) - len, ".%03u", (unsigned) (msec % 1000));
    len += (uint32_t) strftime(ffTimeInternalBuffer + len, ARRAY_SIZE(ffTimeInternalBuffer) - len, "%z", tm);
    return ffTimeInternalBuffer;
}

const char* ffTimeToShortStr(uint64_t msec) {
    if (msec == 0) {
        return "";
    }
    time_t tsec = (time_t) (msec / 1000);

    strftime(ffTimeInternalBuffer, ARRAY_SIZE(ffTimeInternalBuffer), "%F %T", localtime(&tsec));
    return ffTimeInternalBuffer;
}

const char* ffTimeToTimeStr(uint64_t msec) {
    if (msec == 0) {
        return "";
    }
    time_t tsec = (time_t) (msec / 1000);

    uint32_t len = (uint32_t) strftime(ffTimeInternalBuffer, ARRAY_SIZE(ffTimeInternalBuffer), "%T", localtime(&tsec));
    sprintf(ffTimeInternalBuffer + len, ".%03u", (unsigned) (msec % 1000));
    return ffTimeInternalBuffer;
}

#ifdef _WIN32
    #pragma GCC diagnostic pop
#endif

// `birth` is passed by value because `mktime` normalizes it, e.g. Feb 29 to Mar 1 in common years.
// `tm_isdst` is reset so DST is determined for the anniversary year, not inherited from the birth year.
static bool getAnniversary(struct tm birth, int years, time_t* result) {
    birth.tm_year += years;
    birth.tm_isdst = -1;
    // `mktime` sets `tm_wday` on success only. `errno` is not reliable: glibc sets it to ENOENT when
    // /etc/localtime doesn't exist, although the call succeeds.
    birth.tm_wday = -1;
    *result = mktime(&birth);
    return birth.tm_wday != -1;
}

FFTimeGetAgeResult ffTimeGetAge(uint64_t birthMs, uint64_t nowMs) {
    FFTimeGetAgeResult result = {};
    if (__builtin_expect(birthMs == 0 || nowMs < birthMs, 0)) {
        return result;
    }

    time_t birth_s = (time_t) (birthMs / 1000);
    struct tm birth_tm;
#ifdef _WIN32
    if (localtime_s(&birth_tm, &birth_s) != 0) return result;
#else
    if (!localtime_r(&birth_s, &birth_tm)) return result;
#endif

    time_t now_s = (time_t) (nowMs / 1000);
    struct tm now_tm;
#ifdef _WIN32
    if (localtime_s(&now_tm, &now_s) != 0) return result;
#else
    if (!localtime_r(&now_s, &now_tm)) return result;
#endif

    // Compare the real timestamps. `tm_yday` ignores the time of day and is shifted by one after February in leap years.
    int years = now_tm.tm_year - birth_tm.tm_year;
    time_t last_s;
    if (!getAnniversary(birth_tm, years, &last_s)) return result;
    if (last_s > now_s && !getAnniversary(birth_tm, --years, &last_s)) return result;

    time_t next_s;
    if (!getAnniversary(birth_tm, years + 1, &next_s) || next_s <= last_s) return result;

    uint32_t diff_s = (uint32_t) (now_s - last_s);
    result.years = (uint32_t) years;
    result.daysOfYear = diff_s / (24 * 60 * 60);
    result.yearsFraction = (double) diff_s / (double) (next_s - last_s) + years;
    return result;
}

#ifdef _WIN32
double ffQpcMultiplier;

[[gnu::constructor]] static void ffTimeInitQpcMultiplier(void) {
    LARGE_INTEGER frequency;
    RtlQueryPerformanceFrequency(&frequency);
    ffQpcMultiplier = 1000. / (double) frequency.QuadPart;
}
#endif
