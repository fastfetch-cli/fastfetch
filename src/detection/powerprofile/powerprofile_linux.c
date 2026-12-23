#include "powerprofile.h"
#include "common/debug.h"
#include "common/io.h"
#include "common/strutil.h"

// https://docs.kernel.org/userspace-api/sysfs-platform_profile.html
static const char* platformProfileToDisplay(const char* value) {
    if (ffStrEquals(value, "low-power")) return "Power Saver";
    if (ffStrEquals(value, "quiet")) return "Quiet";
    if (ffStrEquals(value, "cool")) return "Cool";
    if (ffStrEquals(value, "balanced")) return "Balanced";
    if (ffStrEquals(value, "balanced-performance")) return "Balanced Performance";
    if (ffStrEquals(value, "performance")) return "Performance";
    return nullptr;
}

// https://docs.kernel.org/admin-guide/pm/cpufreq.html -- energy performance preference
static const char* eppToDisplay(const char* value) {
    if (ffStrEquals(value, "power")) return "Power Saver";
    if (ffStrEquals(value, "balance_power")) return "Balanced Power";
    if (ffStrEquals(value, "default")) return "Balanced";
    if (ffStrEquals(value, "balance_performance")) return "Balanced Performance";
    if (ffStrEquals(value, "performance")) return "Performance";
    return nullptr;
}

// https://gitlab.freedesktop.org/upower/power-profiles-daemon
static const char* ppdToDisplay(const char* value) {
    if (ffStrEquals(value, "power-saver")) return "Power Saver";
    if (ffStrEquals(value, "balanced")) return "Balanced";
    if (ffStrEquals(value, "performance")) return "Performance";
    return nullptr;
}

// https://tuned-project.org/ -- the profiles used by the power-profiles-daemon compatibility layer
static const char* tunedToDisplay(const char* value) {
    if (ffStrEquals(value, "powersave")) return "Power Saver";
    if (ffStrEquals(value, "balanced") || ffStrEquals(value, "balanced-battery")) return "Balanced";
    if (ffStrEquals(value, "throughput-performance")) return "Performance";
    return nullptr;
}

const char* ffDetectPowerProfile(FFPowerProfileResult* result) {
    FF_STRBUF_AUTO_DESTROY buffer = ffStrbufCreate();

    if (ffReadFileBuffer("/sys/firmware/acpi/platform_profile", &buffer)) {
        ffStrbufTrimSpace(&buffer);
        if (buffer.length > 0) {
            FF_DEBUG("PowerProfile: platform_profile reports \"%s\"", buffer.chars);
            const char* display = platformProfileToDisplay(buffer.chars);
            // Vendors add their own tokens (as listed in platform_profile_choices). They are
            // already human readable, so print them verbatim instead of guessing a label.
            if (display) ffStrbufSetStatic(&result->profile, display);
            else ffStrbufSet(&result->profile, &buffer);
            result->platformApi = "ACPI platform_profile";
            return nullptr;
        }
    }

    // The profile is system wide, so policy0 is representative. On hybrid CPUs each policy
    // carries its own preference and they can disagree; reporting the first one keeps the
    // module to a single line, which is the point of it.
    if (ffReadFileBuffer("/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference", &buffer)) {
        ffStrbufTrimSpace(&buffer);
        if (buffer.length > 0) {
            FF_DEBUG("PowerProfile: energy_performance_preference reports \"%s\"", buffer.chars);
            const char* display = eppToDisplay(buffer.chars);
            if (display) ffStrbufSetStatic(&result->profile, display);
            else ffStrbufSet(&result->profile, &buffer);
            result->platformApi = "cpufreq energy_performance_preference";
            return nullptr;
        }
    }

    // TuneD is the power manager on Fedora and is also what Fedora Asahi Remix uses for its
    // power profiles. It does not necessarily expose platform_profile or an EPP interface.
    if (ffReadFileBuffer(FASTFETCH_TARGET_DIR_ROOT "/etc/tuned/active_profile", &buffer)) {
        ffStrbufTrimSpace(&buffer);
        if (buffer.length > 0) {
            FF_DEBUG("PowerProfile: tuned active_profile reports \"%s\"", buffer.chars);
            const char* display = tunedToDisplay(buffer.chars);
            if (display) ffStrbufSetStatic(&result->profile, display);
            else ffStrbufSet(&result->profile, &buffer);
            result->platformApi = "tuned active_profile";
            return nullptr;
        }
    }

    // power-profiles-daemon keeps the selected profile in a small INI file. Reading it covers
    // systems whose driver does not back the profile with platform_profile or EPP.
    if (ffReadFileBuffer(FASTFETCH_TARGET_DIR_ROOT "/var/lib/power-profiles-daemon/state.ini", &buffer) &&
        (ffStrbufSubstrAfterFirstS(&buffer, "\nProfile=") || ffStrbufSubstrAfterFirstS(&buffer, "Profile="))) {
        ffStrbufSubstrBeforeFirstC(&buffer, '\n');
        ffStrbufTrimSpace(&buffer);
        if (buffer.length > 0) {
            FF_DEBUG("PowerProfile: power-profiles-daemon reports \"%s\"", buffer.chars);
            const char* display = ppdToDisplay(buffer.chars);
            if (display) ffStrbufSetStatic(&result->profile, display);
            else ffStrbufSet(&result->profile, &buffer);
            result->platformApi = "power-profiles-daemon state";
            return nullptr;
        }
    }

    return "No ACPI platform profile, cpufreq energy performance preference, TuneD profile or power-profiles-daemon state found";
}
