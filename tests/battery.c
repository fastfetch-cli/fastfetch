#include "common/io.h"
#include "common/textModifier.h"
#include "detection/battery/battery.h"

#include <fcntl.h>
#include <stdlib.h>

static void writeFixture(const char* battery, const char* file, const char* value) {
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreateF("battery-test/%s/%s", battery, file);
    if (!ffWriteFileData(path.chars, strlen(value), value)) {
        perror(path.chars);
        exit(1);
    }
}

static void verifyTimeRemaining(const char* battery, int32_t expected, int lineNo) {
    FF_STRBUF_AUTO_DESTROY path = ffStrbufCreateF("battery-test/%s", battery);
    FF_AUTO_CLOSE_FD int dfd = open(path.chars, O_RDONLY | O_CLOEXEC | O_PATH | O_DIRECTORY);
    if (dfd < 0) {
        perror(path.chars);
        exit(1);
    }

    int32_t actual = ffBatteryGetTimeRemainingLinux(dfd);
    if (actual != expected) {
        fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] %s: expected %d, got %d\n" FASTFETCH_TEXT_MODIFIER_RESET, lineNo, battery, expected, actual);
        exit(1);
    }
}

#define VERIFY(battery, expected) verifyTimeRemaining((battery), (expected), __LINE__)

int main(void) {
    // Reported directly by the driver
    writeFixture("time", "time_to_empty_now", "5400\n");
    writeFixture("time", "charge_now", "2500000\n");
    writeFixture("time", "current_now", "1000000\n");
    VERIFY("time", 5400);

    // Charge in µAh, current in µA
    writeFixture("charge", "charge_now", "2500000\n");
    writeFixture("charge", "current_now", "1000000\n");
    VERIFY("charge", 9000);

    writeFixture("charge-negative", "charge_now", "2500000\n");
    writeFixture("charge-negative", "current_now", "-1000000\n");
    VERIFY("charge-negative", 9000);

    // Energy in µWh, power in µW
    writeFixture("energy", "energy_now", "25000000\n");
    writeFixture("energy", "power_now", "10000000\n");
    VERIFY("energy", 9000);

    writeFixture("energy-negative", "energy_now", "25000000\n");
    writeFixture("energy-negative", "power_now", "-10000000\n");
    VERIFY("energy-negative", 9000);

    // 3 kWh at 1 kW, the product doesn't fit in 32 bits
    writeFixture("energy-large", "energy_now", "3000000000\n");
    writeFixture("energy-large", "power_now", "1000000000\n");
    VERIFY("energy-large", 10800);

    // Falls back to energy when the charge pair can't be used
    writeFixture("charge-zero-current", "charge_now", "2500000\n");
    writeFixture("charge-zero-current", "current_now", "0\n");
    writeFixture("charge-zero-current", "energy_now", "25000000\n");
    writeFixture("charge-zero-current", "power_now", "10000000\n");
    VERIFY("charge-zero-current", 9000);

    // Unknown
    writeFixture("energy-zero-power", "energy_now", "25000000\n");
    writeFixture("energy-zero-power", "power_now", "0\n");
    VERIFY("energy-zero-power", -1);

    writeFixture("energy-zero", "energy_now", "0\n");
    writeFixture("energy-zero", "power_now", "10000000\n");
    VERIFY("energy-zero", -1);

    writeFixture("energy-no-power", "energy_now", "25000000\n");
    VERIFY("energy-no-power", -1);

    writeFixture("energy-invalid-power", "energy_now", "25000000\n");
    writeFixture("energy-invalid-power", "power_now", "N/A\n");
    VERIFY("energy-invalid-power", -1);

    // Doesn't fit in int32_t
    writeFixture("energy-too-long", "energy_now", "100000000\n");
    writeFixture("energy-too-long", "power_now", "1\n");
    VERIFY("energy-too-long", -1);

    writeFixture("empty", "capacity", "50\n");
    VERIFY("empty", -1);

    return 0;
}
