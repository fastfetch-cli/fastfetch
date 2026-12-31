#include "bios.h"

#include <deviceinfo.h>

const char* ffDetectBios(FFBiosResult* bios) {
    const char* bootloader = OH_GetBootloaderVersion();
    if (bootloader && *bootloader)
        ffStrbufSetS(&bios->version, bootloader);

    if (ffStrbufIgnCaseEqualS(&bios->version, "unknown") ||
        ffStrbufIgnCaseEqualS(&bios->version, "bootloader")) {
        ffStrbufClear(&bios->version);
    }

    ffStrbufSetStatic(&bios->type, "Bootloader");
    return nullptr;
}
