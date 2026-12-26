#include "detection/cpuusage/cpuusage.h"
#include "common/mallocHelper.h"
#include "common/debug.h"

#include <ntstatus.h>
#include <windows.h>
#include <wchar.h>
#include "common/windows/perflib_.h"
#include "common/windows/nt.h"

static const char* getInfoByNqsi(FFlist* cpuTimes) {
    // NtQuerySystemInformation(SystemProcessorPerformanceInformation) only covers the processor
    // group of the calling thread, which is not guaranteed to be group 0. Query every processor
    // group through NtQuerySystemInformationEx, starting from group 0, until the kernel rejects
    // the group number (STATUS_INVALID_PARAMETER).
    // A processor group holds at most 64 logical processors and Windows has at most 64 groups,
    // so this fixed buffer never truncates. Note the kernel reports a too-small buffer as
    // success with a truncated length instead of STATUS_INFO_LENGTH_MISMATCH.
    SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION pinfo[64];
    for (uint16_t group = 0; group < 64; ++group) {
        ULONG size = 0;
        NTSTATUS status = NtQuerySystemInformationEx(SystemProcessorPerformanceInformation, &group, sizeof(group), pinfo, sizeof(pinfo), &size);
        if (!NT_SUCCESS(status)) {
            if (group == 0) {
                FF_DEBUG("NtQuerySystemInformationEx(SystemProcessorPerformanceInformation) failed: %s", ffDebugNtStatus(status));
                return "NtQuerySystemInformationEx(SystemProcessorPerformanceInformation) failed";
            }
            break; // no more processor groups
        }

        uint32_t count = size / sizeof(SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION);
        if (count == 0) {
            break;
        }

        for (uint32_t i = 0; i < count; ++i) {
            SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION* coreInfo = pinfo + i;

            // KernelTime includes IdleTime and DpcTime.
            coreInfo->KernelTime.QuadPart -= coreInfo->IdleTime.QuadPart;

            uint64_t inUse = (uint64_t) (coreInfo->UserTime.QuadPart + coreInfo->KernelTime.QuadPart);
            uint64_t total = inUse + (uint64_t) coreInfo->IdleTime.QuadPart;

            FFCpuUsageInfo* info = FF_LIST_ADD(FFCpuUsageInfo, *cpuTimes);
            *info = (FFCpuUsageInfo) {
                .inUseAll = inUse,
                .totalAll = total,
            };
        }
    }

    return nullptr;
}

typedef struct FFCpuUsagePerflibInfo {
    uint32_t index;
    FFCpuUsageInfo usage;
} FFCpuUsagePerflibInfo;

static int comparePerflibInfo(const void* a, const void* b) {
    const FFCpuUsagePerflibInfo* x = (const FFCpuUsagePerflibInfo*) a;
    const FFCpuUsagePerflibInfo* y = (const FFCpuUsagePerflibInfo*) b;
    return (x->index > y->index) - (x->index < y->index);
}

// Perflib returns instances in reverse registration order (`_Total`, `0,_Total`, `0,23`, ..., `0,0`).
// Parse `group,index` from the instance name to map each instance back to its logical core.
static uint32_t parsePerflibInstanceIndex(const wchar_t* name) {
    wchar_t* end = nullptr;
    unsigned long group = wcstoul(name, &end, 10);
    if (*end == L',') {
        unsigned long core = wcstoul(end + 1, nullptr, 10);
        return (uint32_t) (group * 64 + core);
    }
    return (uint32_t) group;
}

static const char* getInfoByPerflib(FFlist* cpuTimes) {
    static HANDLE hQuery = nullptr;

    if (hQuery == nullptr) {
        struct FFPerfQuerySpec {
            PERF_COUNTER_IDENTIFIER Identifier;
            WCHAR Name[16];
        } querySpec = {
            .Identifier = {
                // Processor Information GUID
                // HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Perflib\_V2Providers\{383487a6-3676-4870-a4e7-d45b30c35629}\{b4fc721a-0378-476f-89ba-a5a79f810b36}
                .CounterSetGuid = { 0xb4fc721a, 0x0378, 0x476f, { 0x89, 0xba, 0xa5, 0xa7, 0x9f, 0x81, 0x0b, 0x36 } },
                .Size = sizeof(querySpec),
                .CounterId = PERF_WILDCARD_COUNTER, // https://learn.microsoft.com/en-us/windows/win32/perfctrs/using-the-perflib-functions-to-consume-counter-data
                .InstanceId = PERF_WILDCARD_COUNTER,
            },
            .Name = PERF_WILDCARD_INSTANCE,
        };

        DWORD ret = PerfOpenQueryHandle(nullptr, &hQuery);
        if (ret != ERROR_SUCCESS) {
            FF_DEBUG("PerfOpenQueryHandle() failed: %s", ffDebugWin32Error(ret));
            PerfCloseQueryHandle(hQuery);
            hQuery = INVALID_HANDLE_VALUE;
            return "PerfOpenQueryHandle() failed";
        }

        ret = PerfAddCounters(hQuery, &querySpec.Identifier, sizeof(querySpec));
        if (ret != ERROR_SUCCESS) {
            FF_DEBUG("PerfAddCounters() failed: %s", ffDebugWin32Error(ret));
            PerfCloseQueryHandle(hQuery);
            hQuery = INVALID_HANDLE_VALUE;
            return "PerfAddCounters() failed";
        }

        if (querySpec.Identifier.Status != ERROR_SUCCESS) {
            FF_DEBUG("PerfAddCounters() reports invalid identifier: %s", ffDebugWin32Error(querySpec.Identifier.Status));
            PerfCloseQueryHandle(hQuery);
            hQuery = INVALID_HANDLE_VALUE;
            return "PerfAddCounters() reports invalid identifier";
        }
    }

    if (hQuery == INVALID_HANDLE_VALUE) {
        FF_DEBUG("Init hQuery failed");
        return "Init hQuery failed";
    }

    DWORD dataSize = 0;
    DWORD ret = PerfQueryCounterData(hQuery, nullptr, 0, &dataSize);
    if (ret != ERROR_NOT_ENOUGH_MEMORY) {
        FF_DEBUG("PerfQueryCounterData(nullptr) failed: %s", ffDebugWin32Error(ret));
        return "PerfQueryCounterData(nullptr) failed";
    }

    if (dataSize <= sizeof(PERF_DATA_HEADER) + sizeof(PERF_COUNTER_HEADER)) {
        FF_DEBUG("instance doesn't exist");
        return "instance doesn't exist";
    }

    FF_AUTO_FREE PERF_DATA_HEADER* const pDataHeader = (PERF_DATA_HEADER*) malloc(dataSize);
    ret = PerfQueryCounterData(hQuery, pDataHeader, dataSize, &dataSize);
    if (ret != ERROR_SUCCESS) {
        FF_DEBUG("PerfQueryCounterData(pDataHeader) failed: %s", ffDebugWin32Error(ret));
        return "PerfQueryCounterData(pDataHeader) failed";
    }

    PERF_COUNTER_HEADER* pCounterHeader = (PERF_COUNTER_HEADER*) (pDataHeader + 1);
    if (pCounterHeader->dwType != PERF_COUNTERSET) {
        FF_DEBUG("Invalid counter type");
        return "Invalid counter type";
    }

    PERF_MULTI_COUNTERS* pMultiCounters = (PERF_MULTI_COUNTERS*) (pCounterHeader + 1);
    if (pMultiCounters->dwCounters == 0) {
        FF_DEBUG("No CPU counters found");
        return "No CPU counters found";
    }

    PERF_MULTI_INSTANCES* pMultiInstances = (PERF_MULTI_INSTANCES*) ((BYTE*) pMultiCounters + pMultiCounters->dwSize);
    if (pMultiInstances->dwInstances == 0) {
        FF_DEBUG("No CPU instances found");
        return "No CPU instances found";
    }

    PERF_INSTANCE_HEADER* pInstanceHeader = (PERF_INSTANCE_HEADER*) (pMultiInstances + 1);
    FF_LIST_AUTO_DESTROY cores = ffListCreate();
    for (DWORD iInstance = 0; iInstance < pMultiInstances->dwInstances; ++iInstance) {
        const wchar_t* instanceName = (const wchar_t*) ((BYTE*) pInstanceHeader + sizeof(*pInstanceHeader));

        PERF_COUNTER_DATA* pCounterData = (PERF_COUNTER_DATA*) ((BYTE*) pInstanceHeader + pInstanceHeader->Size);

        uint64_t processorUtility = UINT64_MAX, utilityBase = UINT64_MAX;
        for (ULONG iCounter = 0; iCounter != pMultiCounters->dwCounters; iCounter++) {
            DWORD* pCounterIds = (DWORD*) (pMultiCounters + 1);
            // https://learn.microsoft.com/en-us/windows/win32/perfctrs/using-the-perflib-functions-to-consume-counter-data
            switch (pCounterIds[iCounter]) {
                case 26: // % Processor Utility (#26, Type=PERF_AVERAGE_BULK)
                    assert(pCounterData->dwDataSize == sizeof(uint64_t));
                    processorUtility = *(uint64_t*) (pCounterData + 1);
                    break;
                case 27: // % Utility Base (#27, Type=PERF_AVERAGE_BASE)
                    assert(pCounterData->dwDataSize == sizeof(uint32_t));
                    utilityBase = *(uint32_t*) (pCounterData + 1) * 100LLU;
                    break;
            }

            pCounterData = (PERF_COUNTER_DATA*) ((BYTE*) pCounterData + pCounterData->dwSize);
        }

        if (wcschr(instanceName, L'_') == nullptr /* ignore `_Total` */) {
            if (processorUtility == UINT64_MAX) {
                FF_DEBUG("Counter \"%% Processor Utility\" are not supported");
                return "Counter \"% Processor Utility\" are not supported";
            }

            FFCpuUsagePerflibInfo* info = FF_LIST_ADD(FFCpuUsagePerflibInfo, cores);
            *info = (FFCpuUsagePerflibInfo) {
                .index = parsePerflibInstanceIndex(instanceName),
                .usage = {
                    .inUseAll = processorUtility,
                    .totalAll = utilityBase,
                },
            };
        }

        pInstanceHeader = (PERF_INSTANCE_HEADER*) pCounterData;
    }

    ffListSort(&cores, sizeof(FFCpuUsagePerflibInfo), comparePerflibInfo);
    FF_LIST_FOR_EACH (FFCpuUsagePerflibInfo, core, cores) {
        FFCpuUsageInfo* info = FF_LIST_ADD(FFCpuUsageInfo, *cpuTimes);
        *info = core->usage;
    }

    return nullptr;
}

const char* ffGetCpuUsageInfo(FFlist* cpuTimes) {
    const char* error = nullptr;

    if (ffIsWindows10OrGreater()) {
        error = getInfoByPerflib(cpuTimes);
        FF_DEBUG("Get CPU usage info by Perflib: %s", error ?: "success");
        if (!error) {
            return nullptr;
        }
        ffListClear(cpuTimes);
    }

    error = getInfoByNqsi(cpuTimes);
    FF_DEBUG("Get CPU usage info by NtQuerySystemInformation: %s", error ?: "success");
    return error;
}
