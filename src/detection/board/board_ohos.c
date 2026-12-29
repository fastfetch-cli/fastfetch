#include "board.h"

#include <deviceinfo.h>

const char* ffDetectBoard(FFBoardResult* board) {
    const char* hardwareModel = OH_GetHardwareModel();
    if (hardwareModel && *hardwareModel)
        ffStrbufSetS(&board->name, hardwareModel);

    const char* manufacturer = OH_GetManufacture();
    if (manufacturer && *manufacturer)
        ffStrbufSetS(&board->vendor, manufacturer);

    return nullptr;
}
