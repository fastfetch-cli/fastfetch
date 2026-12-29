#include "bios.h"
#include "common/settings.h"

const char* ffDetectBios(FFBiosResult* bios) {
    if (!ffSettingsGetOHOSParameter("const.comp.hw_hiboot_version", &bios->version)) {
        ffSettingsGetOHOSParameter("const.comp.chipset_version", &bios->version);
    }

    ffStrbufSetStatic(&bios->type, "Bootloader");
    return nullptr;
}
