#define INITGUID

#include "npu.h"
#include "common/debug.h"
#include "common/windows/unicode.h"
#include "common/mallocHelper.h"

#include <windows.h>
#include <cfgmgr32.h>
#include <devpkey.h>

#define GUID_DEVCLASS_COMPUTEACCELERATOR_STRING L"{f01a9d53-3ff6-48d2-9f97-c8a7004be10c}"

const char* ffDetectNpu(FFlist* devices) {
    ULONG idListLength = 0;
    CONFIGRET status = CM_Get_Device_ID_List_SizeW(&idListLength, GUID_DEVCLASS_COMPUTEACCELERATOR_STRING, CM_GETIDLIST_FILTER_PRESENT | CM_GETIDLIST_FILTER_CLASS);
    if (status != CR_SUCCESS) {
        FF_DEBUG("CM_Get_Device_ID_List_SizeW failed: %s", ffDebugConfigRet(status));
        return "CM_Get_Device_ID_List_SizeW failed";
    }
    if (idListLength <= 1) {
        // A multi-sz list with no entry is a single terminating null character
        FF_DEBUG("No ComputeAccelerator devices are present");
        return nullptr;
    }
    FF_DEBUG("ComputeAccelerator id list size: %lu chars", idListLength);

    FF_AUTO_FREE wchar_t* idList = (wchar_t*) malloc((size_t) idListLength * sizeof(wchar_t));
    if (!idList) {
        FF_DEBUG("malloc(%lu * sizeof(wchar_t)) failed", idListLength);
        return "malloc() failed";
    }

    status = CM_Get_Device_ID_ListW(GUID_DEVCLASS_COMPUTEACCELERATOR_STRING, idList, idListLength, CM_GETIDLIST_FILTER_PRESENT | CM_GETIDLIST_FILTER_CLASS);
    if (status != CR_SUCCESS) {
        FF_DEBUG("CM_Get_Device_ID_ListW failed: %s", ffDebugConfigRet(status));
        return "CM_Get_Device_ID_ListW failed";
    }

    for (const wchar_t* deviceId = idList; *deviceId; deviceId += wcslen(deviceId) + 1) {
        FF_STRBUF_AUTO_DESTROY idUtf8 = ffStrbufCreateWS(deviceId);
        FF_DEBUG("Enumerated device: %s", idUtf8.chars);

        DEVINST devInst = 0;
        CONFIGRET locateStatus = CM_Locate_DevNodeW(&devInst, (DEVINSTID_W) deviceId, CM_LOCATE_DEVNODE_NORMAL);
        if (locateStatus != CR_SUCCESS) {
            FF_DEBUG("  CM_Locate_DevNodeW failed: %s", ffDebugConfigRet(locateStatus));
            continue;
        }

        FFNpuDevice* device = FF_LIST_ADD(FFNpuDevice, *devices);
        ffStrbufInit(&device->name);
        device->frequency = 0; // CMAPI exposes no stable per-NPU frequency property.
        device->coreCount = 0; // CMAPI exposes no stable core-count property.

        // FriendlyName / DeviceDesc are the closest thing to a marketing name in the devnode.
        static const DEVPROPKEY* nameKeys[] = { &DEVPKEY_NAME, &DEVPKEY_Device_DeviceDesc };
        for (size_t i = 0; i < ARRAY_SIZE(nameKeys); ++i) {
            DEVPROPTYPE propType = DEVPROP_TYPE_EMPTY;
            ULONG propSize = 0;
            // A null buffer queries the required size and reports CR_BUFFER_SMALL on success.
            CONFIGRET propStatus = CM_Get_DevNode_PropertyW(devInst, nameKeys[i], &propType, nullptr, &propSize, 0);
            if (propStatus != CR_BUFFER_SMALL || propType != DEVPROP_TYPE_STRING || propSize < sizeof(wchar_t)) {
                continue;
            }

            FF_AUTO_FREE wchar_t* buffer = (wchar_t*) malloc(propSize);
            if (!buffer) {
                continue;
            }
            if (CM_Get_DevNode_PropertyW(devInst, nameKeys[i], &propType, (PBYTE) buffer, &propSize, 0) == CR_SUCCESS) {
                ffStrbufSetNWS(&device->name, (propSize - sizeof(wchar_t)) / sizeof(wchar_t), buffer);
                ffStrbufTrimSpace(&device->name);
                if (device->name.length) {
                    FF_DEBUG("  name from property %zu: %s", i, device->name.chars);
                    break;
                }
            }
        }

        if (!device->name.length) {
            FF_DEBUG("  no friendly name property, using fallback \"NPU\"");
            ffStrbufSetS(&device->name, "NPU");
        }
    }

    FF_DEBUG("Detected %u NPU device(s)", devices->length);
    return nullptr;
}
