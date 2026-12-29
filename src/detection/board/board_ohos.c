#include "board.h"
#include "common/settings.h"

const char* ffDetectBoard(FFBoardResult* board) {
    if (!ffSettingsGetOHOSParameter("const.product.hardwareversion", &board->name)) {
        ffSettingsGetOHOSParameter("const.cust.devmodel", &board->name);
    }

    if (!ffSettingsGetOHOSParameter("const.product.manufacturer", &board->vendor)) {
        ffSettingsGetOHOSParameter("const.cust.vendor", &board->vendor);
    }

    if (!ffSettingsGetOHOSParameter("const.comp.chipset_version", &board->version)) {
        ffSettingsGetOHOSParameter("const.product.hardwareprofile", &board->version);
    }

    return nullptr;
}
