#include "smc_temps.h"
#include "common/apple/cf_helpers.h"
#include "common/debug.h"
#include "common/strutil.h"

#include <stdint.h>
#include <IOKit/IOKitLib.h>

static const char kSmcCmdReadBytes = 5;
static const char kSmcCmdReadKeyInfo = 9;
static const uint32_t kKernelIndexSmc = 2;

typedef struct
{
    char major;
    char minor;
    char build;
    char reserved[1];
    uint16_t release;
} SmcKeyData_vers_t;

typedef struct
{
    uint16_t version;
    uint16_t length;
    uint32_t cpuPLimit;
    uint32_t gpuPLimit;
    uint32_t memPLimit;
} SmcKeyData_pLimitData_t;

typedef struct
{
    uint32_t dataSize;
    uint32_t dataType;
    char dataAttributes;
} SmcKeyData_keyInfo_t;

typedef unsigned char SmcBytes_t[32];

typedef struct
{
    uint32_t key;
    SmcKeyData_vers_t vers;
    SmcKeyData_pLimitData_t pLimitData;
    SmcKeyData_keyInfo_t keyInfo;
    char result;
    char status;
    char data8;
    uint32_t data32;
    SmcBytes_t bytes;
} SmcKeyData_t;

typedef char UInt32Char_t[5];

typedef struct
{
    UInt32Char_t key;
    uint32_t dataSize;
    UInt32Char_t dataType;
    SmcBytes_t bytes;
} SmcVal_t;

static uint32_t smcStrtoul(const char* str, int size, int base) {
    uint32_t total = 0;

    for (int i = 0; i < size; i++) {
        if (base == 16) {
            total += (uint32_t) (str[i] << (size - 1 - i) * 8);
        } else {
            total += (uint32_t) ((unsigned char) (str[i]) << (size - 1 - i) * 8);
        }
    }
    return total;
}

static void smcUltostr(char* str, uint32_t val) {
    str[0] = (char) (val >> 24);
    str[1] = (char) (val >> 16);
    str[2] = (char) (val >> 8);
    str[3] = (char) val;
    str[4] = '\0';
}

static const char* smcCall(io_connect_t conn, uint32_t selector, SmcKeyData_t* inputStructure, SmcKeyData_t* outputStructure) {
    size_t size = sizeof(SmcKeyData_t);

    const IOReturn callStatus = IOConnectCallStructMethod(conn, selector, inputStructure, size, outputStructure, &size);
    if (callStatus != kIOReturnSuccess) {
        FF_DEBUG("IOConnectCallStructMethod(selector=%u, command=%u) failed: IOReturn 0x%08x",
            selector, (uint32_t) (unsigned char) inputStructure->data8, (unsigned) callStatus);
        return "IOConnectCallStructMethod(conn) failed";
    }
    return nullptr;
}

// Provides key info, using a cache to dramatically improve the energy impact of smcFanControl
static const char* smcGetKeyInfo(io_connect_t conn, const uint32_t key, SmcKeyData_keyInfo_t* key_info) {
    SmcKeyData_t inputStructure = { 0 };
    SmcKeyData_t outputStructure = { 0 };

    inputStructure.key = key;
    inputStructure.data8 = kSmcCmdReadKeyInfo;

    const char* error = smcCall(conn, kKernelIndexSmc, &inputStructure, &outputStructure);
    if (error) {
        return error;
    }

    *key_info = outputStructure.keyInfo;
    return nullptr;
}

static const char* smcReadSmcVal(io_connect_t conn, const UInt32Char_t key, SmcVal_t* val) {
    SmcKeyData_t inputStructure = { 0 };
    SmcKeyData_t outputStructure = { 0 };

    inputStructure.key = smcStrtoul(key, 4, 16);
    strcpy(val->key, key);

    const char* error = smcGetKeyInfo(conn, inputStructure.key, &outputStructure.keyInfo);
    if (error) {
        return error;
    }

    val->dataSize = outputStructure.keyInfo.dataSize;
    smcUltostr(val->dataType, outputStructure.keyInfo.dataType);
    inputStructure.keyInfo.dataSize = val->dataSize;
    inputStructure.data8 = kSmcCmdReadBytes;

    error = smcCall(conn, kKernelIndexSmc, &inputStructure, &outputStructure);
    if (error) {
        return error;
    }

    memcpy(val->bytes, outputStructure.bytes, sizeof(outputStructure.bytes));

    return nullptr;
}

static const char* smcOpen(io_connect_t* conn) {
    FF_IOOBJECT_AUTO_RELEASE io_object_t device = IOServiceGetMatchingService(MACH_PORT_NULL, IOServiceMatching("AppleSMC"));
    if (!device) {
        FF_DEBUG("IOKit has no AppleSMC service");
        return "No SMC device found";
    }

    const IOReturn openStatus = IOServiceOpen(device, mach_task_self(), 0, conn);
    if (openStatus != kIOReturnSuccess) {
        FF_DEBUG("IOServiceOpen(AppleSMC) failed: IOReturn 0x%08x", (unsigned) openStatus);
        return "IOServiceOpen() failed";
    }

    return nullptr;
}

static const char* smcReadValue(io_connect_t conn, const UInt32Char_t key, double* value) {
    SmcVal_t val = { 0 };
    const char* error = smcReadSmcVal(conn, key, &val);
    if (error != nullptr) {
        return error;
    }
    if (val.dataSize == 0) {
        FF_DEBUG("The SMC key %s reported a data size of 0", key);
        return "Empty SMC result";
    }

    switch (val.dataType[0]) {
        case 'u': // unsigned integer types
            if (val.dataType[1] == 'i') {
                switch (val.dataSize) {
                    case 1:
                        *value = *(uint8_t*) (val.bytes);
                        break;
                    case 2:
                        *value = ntohs(*(uint16_t*) (val.bytes));
                        break;
                    case 4:
                        *value = ntohl(*(uint32_t*) (val.bytes));
                        break;
                    case 8:
                        *value = (double) ntohll(*(uint64_t*) (val.bytes));
                        break;
                    default:
                        FF_DEBUG("SMC key %s: unsigned type %s has an unsupported size of %u bytes",
                            key, val.dataType, val.dataSize);
                        return "Unsupported SMC unsigned integer data size";
                }
            } else {
                FF_DEBUG("SMC key %s: unsupported unsigned type %s", key, val.dataType);
                return "Unsupported SMC unsigned data type";
            }
            break;

        case 'f': // floating point types
            if (ffStrEquals(val.dataType, "flt ") && val.dataSize == 4) {
                *value = *(float*) (val.bytes);
            } else if (val.dataType[1] == 'p' && val.dataSize == 2) // fixed point types
            {
                if (ffStrEquals(val.dataType, "fp1f")) {
                    *value = ntohs(*(uint16_t*) (val.bytes)) / 32768.0;
                } else if (ffStrEquals(val.dataType, "fp4c")) {
                    *value = ntohs(*(uint16_t*) (val.bytes)) / 4096.0;
                } else if (ffStrEquals(val.dataType, "fp5b")) {
                    *value = ntohs(*(uint16_t*) (val.bytes)) / 2048.0;
                } else if (ffStrEquals(val.dataType, "fp6a")) {
                    *value = ntohs(*(uint16_t*) (val.bytes)) / 1024.0;
                } else if (ffStrEquals(val.dataType, "fp79")) {
                    *value = ntohs(*(uint16_t*) (val.bytes)) / 512.0;
                } else if (ffStrEquals(val.dataType, "fp88")) {
                    *value = ntohs(*(uint16_t*) (val.bytes)) / 256.0;
                } else if (ffStrEquals(val.dataType, "fpa6")) {
                    *value = ntohs(*(uint16_t*) (val.bytes)) / 64.0;
                } else if (ffStrEquals(val.dataType, "fpc4")) {
                    *value = ntohs(*(uint16_t*) (val.bytes)) / 16.0;
                } else if (ffStrEquals(val.dataType, "fpe2")) {
                    *value = ntohs(*(uint16_t*) (val.bytes)) / 4.0;
                } else {
                    FF_DEBUG("SMC key %s: unsupported fixed point type %s of %u bytes",
                        key, val.dataType, val.dataSize);
                    return "Unsupported SMC floating point data type";
                }
            } else {
                FF_DEBUG("SMC key %s: unsupported floating point type %s of %u bytes",
                    key, val.dataType, val.dataSize);
                return "Unsupported SMC floating point data type";
            }
            break;

        case 's': // signed integer types
            if (val.dataType[1] == 'i') {
                switch (val.dataSize) {
                    case 1:
                        *value = *(int8_t*) (val.bytes);
                        break;
                    case 2:
                        *value = ntohs(*(int16_t*) (val.bytes));
                        break;
                    case 4:
                        *value = ntohl(*(int32_t*) (val.bytes));
                        break;
                    case 8:
                        *value = (double) ntohll(*(int64_t*) (val.bytes));
                        break;
                    default:
                        FF_DEBUG("SMC key %s: signed type %s has an unsupported size of %u bytes",
                            key, val.dataType, val.dataSize);
                        return "Unsupported SMC signed integer data size";
                }
            } else if (val.dataType[1] == 'p' && val.dataSize == 2) // signed fixed point types
            {
                if (ffStrEquals(val.dataType, "sp1e")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 16384.0;
                } else if (ffStrEquals(val.dataType, "sp3c")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 4096.0;
                } else if (ffStrEquals(val.dataType, "sp4b")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 2048.0;
                } else if (ffStrEquals(val.dataType, "sp5a")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 1024.0;
                } else if (ffStrEquals(val.dataType, "sp69")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 512.0;
                } else if (ffStrEquals(val.dataType, "sp78")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 256.0;
                } else if (ffStrEquals(val.dataType, "sp87")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 128.0;
                } else if (ffStrEquals(val.dataType, "sp96")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 64.0;
                } else if (ffStrEquals(val.dataType, "spb4")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 16.0;
                } else if (ffStrEquals(val.dataType, "spf0")) {
                    *value = (int16_t) ntohs(*(int16_t*) (val.bytes)) / 1.0;
                } else {
                    FF_DEBUG("SMC key %s: unsupported signed fixed point type %s of %u bytes",
                        key, val.dataType, val.dataSize);
                    return "Unsupported SMC signed integer data type";
                }
            } else {
                FF_DEBUG("SMC key %s: unsupported signed type %s", key, val.dataType);
                return "Unsupported SMC signed data type";
            }
            break;

        case '{': // special types like pwm
            if (ffStrEquals(val.dataType, "{pwm") && val.dataSize == 2) {
                *value = (double) ntohs(*(uint16_t*) (val.bytes)) * 100 / 65536.0;
            } else {
                FF_DEBUG("SMC key %s: unsupported special type %s of %u bytes", key, val.dataType, val.dataSize);
                return "Unsupported SMC special data type";
            }
            break;

        default:
            FF_DEBUG("SMC key %s: unknown data type '%c%c' (%s) of %u bytes",
                key, val.dataType[0] ? val.dataType[0] : '?', val.dataType[1] ? val.dataType[1] : '?',
                val.dataType, val.dataSize);
            return "Unsupported SMC data type";
    }
    return nullptr;
}

static bool detectTemp(io_connect_t conn, const char* sensor, double* sum) {
    double temp = 0;
    const char* error = smcReadValue(conn, sensor, &temp);
    if (error) {
        return false;
    }
    // https://github.com/exelban/stats/blob/14e29c4d60229c363cca9c9d25c30c87b7870830/Modules/Sensors/readers.swift#L124
    if (temp < 10 || temp > 120) {
        return false;
    }
    *sum += temp;
    return true;
}

static io_connect_t conn;

const char* ffDetectSmcSpecificTemp(const char* sensor, double* result) {
    if (!conn) {
        if (smcOpen(&conn) != nullptr) {
            conn = (io_connect_t) -1;
        }
    }
    if (conn == (io_connect_t) -1) {
        return "Could not open SMC connection";
    }

    if (!detectTemp(conn, sensor, result)) {
        FF_DEBUG("The SMC sensor %s could not be read, or read a value outside 10..120", sensor);
        return "Could not read SMC temperature";
    }

    return nullptr;
}

const char* ffDetectSmcTemps(enum FFTempType type, double* result) {
    if (!conn) {
        if (smcOpen(&conn) != nullptr) {
            conn = (io_connect_t) -1;
        }
    }
    if (conn == (io_connect_t) -1) {
        return "Could not open SMC connection";
    }

    uint32_t count = 0;
    *result = 0;

    // https://github.com/exelban/stats/blob/master/Modules/Sensors/values.swift
    switch (type) {
        case FF_TEMP_CPU_X64:
            count += detectTemp(conn, "TC0D", result); // CPU diode
            count += detectTemp(conn, "TC0E", result); // CPU diode virtual
            count += detectTemp(conn, "TC0F", result); // CPU diode filtered
            count += detectTemp(conn, "TC0P", result); // CPU proximity
            break;

        case FF_TEMP_CPU_M1X:
            count += detectTemp(conn, "Tp09", result); // CPU efficient core 1
            count += detectTemp(conn, "Tp0T", result); // CPU efficient core 2

            count += detectTemp(conn, "Tp01", result); // CPU performance core 1
            count += detectTemp(conn, "Tp05", result); // CPU performance core 2
            count += detectTemp(conn, "Tp0D", result); // CPU performance core 3
            count += detectTemp(conn, "Tp0H", result); // CPU performance core 4
            count += detectTemp(conn, "Tp0L", result); // CPU performance core 5
            count += detectTemp(conn, "Tp0P", result); // CPU performance core 6
            count += detectTemp(conn, "Tp0X", result); // CPU performance core 7
            count += detectTemp(conn, "Tp0b", result); // CPU performance core 8
            break;

        case FF_TEMP_CPU_M2X:
            count += detectTemp(conn, "Tp1h", result); // CPU efficiency core 1
            count += detectTemp(conn, "Tp1t", result); // CPU efficiency core 2
            count += detectTemp(conn, "Tp1p", result); // CPU efficiency core 3
            count += detectTemp(conn, "Tp1l", result); // CPU efficiency core 4

            count += detectTemp(conn, "Tp01", result); // CPU performance core 1
            count += detectTemp(conn, "Tp05", result); // CPU performance core 2
            count += detectTemp(conn, "Tp09", result); // CPU performance core 3
            count += detectTemp(conn, "Tp0D", result); // CPU performance core 4
            count += detectTemp(conn, "Tp0X", result); // CPU performance core 5
            count += detectTemp(conn, "Tp0b", result); // CPU performance core 6
            count += detectTemp(conn, "Tp0f", result); // CPU performance core 7
            count += detectTemp(conn, "Tp0j", result); // CPU performance core 8
            break;

        case FF_TEMP_CPU_M3X:
            count += detectTemp(conn, "Te05", result); // CPU efficiency core 1
            count += detectTemp(conn, "Te0L", result); // CPU efficiency core 2
            count += detectTemp(conn, "Te0P", result); // CPU efficiency core 3
            count += detectTemp(conn, "Te0S", result); // CPU efficiency core 4
            count += detectTemp(conn, "Tf04", result); // CPU performance core 1
            count += detectTemp(conn, "Tf09", result); // CPU performance core 2
            count += detectTemp(conn, "Tf0A", result); // CPU performance core 3
            count += detectTemp(conn, "Tf0B", result); // CPU performance core 4
            count += detectTemp(conn, "Tf0D", result); // CPU performance core 5
            count += detectTemp(conn, "Tf0E", result); // CPU performance core 6
            count += detectTemp(conn, "Tf44", result); // CPU performance core 7
            count += detectTemp(conn, "Tf49", result); // CPU performance core 8
            count += detectTemp(conn, "Tf4A", result); // CPU performance core 9
            count += detectTemp(conn, "Tf4B", result); // CPU performance core 10
            count += detectTemp(conn, "Tf4D", result); // CPU performance core 11
            count += detectTemp(conn, "Tf4E", result); // CPU performance core 12
            break;

        case FF_TEMP_CPU_M4X:
            count += detectTemp(conn, "Te05", result); // CPU efficiency core 1
            count += detectTemp(conn, "Te0S", result); // CPU efficiency core 2
            count += detectTemp(conn, "Te09", result); // CPU efficiency core 3
            count += detectTemp(conn, "Te0H", result); // CPU efficiency core 4
            count += detectTemp(conn, "Tp01", result); // CPU performance core 1
            count += detectTemp(conn, "Tp05", result); // CPU performance core 2
            count += detectTemp(conn, "Tp09", result); // CPU performance core 3
            count += detectTemp(conn, "Tp0D", result); // CPU performance core 4
            count += detectTemp(conn, "Tp0V", result); // CPU performance core 5
            count += detectTemp(conn, "Tp0Y", result); // CPU performance core 6
            count += detectTemp(conn, "Tp0b", result); // CPU performance core 7
            count += detectTemp(conn, "Tp0e", result); // CPU performance core 8
            break;

        case FF_TEMP_CPU_M5X:
            count += detectTemp(conn, "Tp00", result); // CPU super core 1
            count += detectTemp(conn, "Tp04", result); // CPU super core 2
            count += detectTemp(conn, "Tp08", result); // CPU super core 3
            count += detectTemp(conn, "Tp0C", result); // CPU super core 4
            count += detectTemp(conn, "Tp0G", result); // CPU super core 5
            count += detectTemp(conn, "Tp0K", result); // CPU super core 6
            count += detectTemp(conn, "Tp0O", result); // CPU performance core 1
            count += detectTemp(conn, "Tp0R", result); // CPU performance core 2
            count += detectTemp(conn, "Tp0U", result); // CPU performance core 3
            count += detectTemp(conn, "Tp0X", result); // CPU performance core 4
            count += detectTemp(conn, "Tp0a", result); // CPU performance core 5
            count += detectTemp(conn, "Tp0d", result); // CPU performance core 6
            count += detectTemp(conn, "Tp0g", result); // CPU performance core 7
            count += detectTemp(conn, "Tp0j", result); // CPU performance core 8
            count += detectTemp(conn, "Tp0m", result); // CPU performance core 9
            count += detectTemp(conn, "Tp0p", result); // CPU performance core 10
            count += detectTemp(conn, "Tp0u", result); // CPU performance core 11
            count += detectTemp(conn, "Tp0y", result); // CPU performance core 12
            break;

        case FF_TEMP_CPU_M6X:
            count += detectTemp(conn, "Tp07", result); // CPU super core 1, probe 1
            count += detectTemp(conn, "Tp09", result); // CPU super core 1, probe 2
            count += detectTemp(conn, "Tp0j", result); // CPU super core 2, probe 1
            count += detectTemp(conn, "Tp0g", result); // CPU super core 2, probe 2

            count += detectTemp(conn, "Tp0I", result); // CPU performance core 1, probe 1
            count += detectTemp(conn, "Tp0E", result); // CPU performance core 1, probe 2
            count += detectTemp(conn, "Tp0L", result); // CPU performance core 2, probe 1
            count += detectTemp(conn, "Tp0G", result); // CPU performance core 2, probe 2
            count += detectTemp(conn, "Tp0d", result); // CPU performance core 3, probe 1
            count += detectTemp(conn, "Tp05", result); // CPU performance core 3, probe 2
            count += detectTemp(conn, "Tp0m", result); // CPU performance core 4, probe 1
            count += detectTemp(conn, "Tp0b", result); // CPU performance core 4, probe 2

            count += detectTemp(conn, "Te07", result); // CPU efficiency cluster 1
            count += detectTemp(conn, "Te08", result); // CPU efficiency cluster 2
            count += detectTemp(conn, "Te09", result); // CPU efficiency cluster 3
            break;

        case FF_TEMP_GPU_INTEL:
            count += detectTemp(conn, "TCGC", result); // GPU Intel Graphics
            goto gpu_unknown;

        case FF_TEMP_GPU_AMD:
            count += detectTemp(conn, "TGDD", result); // GPU AMD Radeon
            goto gpu_unknown;

        case FF_TEMP_GPU_UNKNOWN: // Nvidia?
        gpu_unknown:
            count += detectTemp(conn, "TG0D", result); // GPU diode
            count += detectTemp(conn, "TG0P", result); // GPU proximity
            break;

        case FF_TEMP_GPU_M1X:
            count += detectTemp(conn, "Tg05", result); // GPU 1
            count += detectTemp(conn, "Tg0D", result); // GPU 2
            count += detectTemp(conn, "Tg0L", result); // GPU 3
            count += detectTemp(conn, "Tg0T", result); // GPU 4
            break;

        case FF_TEMP_GPU_M2X:
            count += detectTemp(conn, "Tg0f", result); // GPU 1
            count += detectTemp(conn, "Tg0j", result); // GPU 2
            break;

        case FF_TEMP_GPU_M3X:
            count += detectTemp(conn, "Tf14", result); // GPU 1
            count += detectTemp(conn, "Tf18", result); // GPU 2
            count += detectTemp(conn, "Tf19", result); // GPU 3
            count += detectTemp(conn, "Tf1A", result); // GPU 4
            count += detectTemp(conn, "Tf24", result); // GPU 5
            count += detectTemp(conn, "Tf28", result); // GPU 6
            count += detectTemp(conn, "Tf29", result); // GPU 7
            count += detectTemp(conn, "Tf2A", result); // GPU 8
            break;

        case FF_TEMP_GPU_M4X:
            count += detectTemp(conn, "Tg0G", result); // GPU 1 (Basic)
            count += detectTemp(conn, "Tg0H", result); // GPU 2 (Basic)
            count += detectTemp(conn, "Tg1U", result); // GPU 1 (Pro / Max)
            count += detectTemp(conn, "Tg1k", result); // GPU 2 (Pro / Max)
            count += detectTemp(conn, "Tg0K", result); // GPU 3
            count += detectTemp(conn, "Tg0L", result); // GPU 4
            count += detectTemp(conn, "Tg0d", result); // GPU 5
            count += detectTemp(conn, "Tg0e", result); // GPU 6
            count += detectTemp(conn, "Tg0j", result); // GPU 7
            count += detectTemp(conn, "Tg0k", result); // GPU 8
            break;

        case FF_TEMP_GPU_M5X:
            count += detectTemp(conn, "Tg0U", result); // GPU 1
            count += detectTemp(conn, "Tg0X", result); // GPU 2
            count += detectTemp(conn, "Tg0d", result); // GPU 3
            count += detectTemp(conn, "Tg0g", result); // GPU 4
            count += detectTemp(conn, "Tg0j", result); // GPU 5
            count += detectTemp(conn, "Tg1Y", result); // GPU 6
            count += detectTemp(conn, "Tg1c", result); // GPU 7
            count += detectTemp(conn, "Tg1g", result); // GPU 8
            break;

        case FF_TEMP_GPU_M6X:
            count += detectTemp(conn, "Tg01", result); // GPU 1
            count += detectTemp(conn, "Tg07", result); // GPU 2
            count += detectTemp(conn, "Tg08", result); // GPU 3
            count += detectTemp(conn, "Tg09", result); // GPU 4
            count += detectTemp(conn, "Tg0a", result); // GPU 5
            count += detectTemp(conn, "Tg0b", result); // GPU 6
            count += detectTemp(conn, "Tg0c", result); // GPU 7
            count += detectTemp(conn, "Tg0d", result); // GPU 8
            count += detectTemp(conn, "Tg10", result); // GPU 9
            count += detectTemp(conn, "Tg17", result); // GPU 10
            count += detectTemp(conn, "Tg1a", result); // GPU 11
            count += detectTemp(conn, "Tg1b", result); // GPU 12
            count += detectTemp(conn, "Tg1c", result); // GPU 13
            count += detectTemp(conn, "Tg1d", result); // GPU 14
            count += detectTemp(conn, "Tg1e", result); // GPU 15
            count += detectTemp(conn, "Tg1f", result); // GPU 16
            count += detectTemp(conn, "Tg1g", result); // GPU 17
            count += detectTemp(conn, "Tg1h", result); // GPU 18
            break;

        case FF_TEMP_BATTERY:
            count += detectTemp(conn, "TB1T", result); // Battery
            count += detectTemp(conn, "TB2T", result); // Battery
            break;

        case FF_TEMP_MEMORY:
            count += detectTemp(conn, "Tm02", result); // Memory 1
            count += detectTemp(conn, "Tm06", result); // Memory 2
            count += detectTemp(conn, "Tm08", result); // Memory 3
            count += detectTemp(conn, "Tm09", result); // Memory 4
            count += detectTemp(conn, "Tm0p", result); // Memory Proximity 1 (M4)
            count += detectTemp(conn, "Tm1p", result); // Memory Proximity 2 (M4)
            count += detectTemp(conn, "Tm2p", result); // Memory Proximity 3 (M4)
            break;
    }

    FF_DEBUG("None of the SMC sensors for temp type %d reported a usable reading", (int) type);
    if (count == 0) {
        return "No temperatures detected";
    }

    *result /= count;

    return nullptr;
}
