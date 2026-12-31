#include "common/time.h"
#include "common/textModifier.h"
#include "fastfetch.h"

#include <stdlib.h>

// POSIX TZ rules don't need tzdata, so the DST checks are deterministic. Haiku ignores the DST part.
static void setPosixTz(const char* tz) {
#ifdef _WIN32
    _putenv_s("TZ", tz);
#else
    setenv("TZ", tz, 1);
#endif
    tzset();
}

// Local time, so that the results don't depend on the time zone
static uint64_t localMs(int year, int month, int day, int hour) {
    struct tm tm = { .tm_year = year - 1900, .tm_mon = month - 1, .tm_mday = day, .tm_hour = hour, .tm_isdst = -1 };
    return (uint64_t) mktime(&tm) * 1000;
}

static void verify(uint64_t birth, uint64_t now, uint32_t years, uint32_t daysOfYear, int lineNo) {
    FFTimeGetAgeResult age = ffTimeGetAge(birth, now);
    if (age.years != years || age.daysOfYear != daysOfYear || age.yearsFraction < years || age.yearsFraction > years + 1) {
        fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] expected %u years, %u days, got %u years, %u days (%f years)\n" FASTFETCH_TEXT_MODIFIER_RESET, lineNo, years, daysOfYear, age.years, age.daysOfYear, age.yearsFraction);
        exit(1);
    }
}

#define VERIFY(birth, now, years, daysOfYear) verify((birth), (now), (years), (daysOfYear), __LINE__)

int main(void) {
    // Set a POSIX TZ rule before the first localtime/mktime call so all cases are deterministic
    setPosixTz("EST5EDT,M3.2.0,M11.1.0");

    // Unknown birth time, or birth in the future
    VERIFY(0, localMs(2025, 1, 15, 12), 0, 0);
    VERIFY(localMs(2025, 1, 15, 12), localMs(2025, 1, 15, 11), 0, 0);

    // Same year, and across New Year
    VERIFY(localMs(2025, 1, 15, 12), localMs(2025, 1, 15, 12), 0, 0);
    VERIFY(localMs(2025, 1, 15, 12), localMs(2025, 1, 17, 13), 0, 2);
    VERIFY(localMs(2025, 12, 31, 12), localMs(2026, 1, 1, 13), 0, 1);

    // Anniversary, before and after the time of day of the birth
    VERIFY(localMs(2025, 1, 15, 12), localMs(2026, 1, 15, 11), 0, 364);
    VERIFY(localMs(2025, 1, 15, 12), localMs(2026, 1, 15, 12), 1, 0);
    VERIFY(localMs(2025, 1, 15, 12), localMs(2027, 1, 15, 11), 1, 364);

    // Born in a common year, now in a leap year, and the other way around
    VERIFY(localMs(2023, 3, 1, 12), localMs(2024, 2, 29, 13), 0, 365);
    VERIFY(localMs(2023, 3, 1, 12), localMs(2024, 3, 1, 13), 1, 0);
    VERIFY(localMs(2024, 3, 1, 12), localMs(2025, 3, 1, 13), 1, 0);

    // Born on Feb 29
    VERIFY(localMs(2024, 2, 29, 12), localMs(2025, 2, 28, 13), 0, 365);
    VERIFY(localMs(2024, 2, 29, 12), localMs(2025, 3, 1, 13), 1, 0);
    VERIFY(localMs(2024, 2, 29, 12), localMs(2028, 2, 29, 13), 4, 0);

    // DST start date shifts between years: the anniversary's DST status must not be inherited from birth
    // Noon is 16:00 UTC with DST in 2020, and 17:00 UTC without DST in 2021
    if (localMs(2020, 3, 10, 12) == 1583856000000 && localMs(2021, 3, 10, 12) == 1615395600000) {
        VERIFY(localMs(2020, 3, 10, 12), localMs(2021, 3, 10, 11), 0, 365);
        VERIFY(localMs(2020, 3, 10, 12), localMs(2021, 3, 10, 12), 1, 0);
        VERIFY(localMs(2020, 3, 10, 12), localMs(2021, 3, 19, 12), 1, 8);
    } else {
        puts("The DST rule of TZ isn't supported on this platform. Skipping DST tests");
    }

    // Success
    puts("\e[32mAll tests passed!" FASTFETCH_TEXT_MODIFIER_RESET);
}
