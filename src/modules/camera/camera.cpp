  extern "C" {
#include "common/printing.h"
#include "common/jsonconfig.h"
#include "modules/camera/camera.h"
}
#include "detection/camera/camera.h"
#include "common/format.hpp"
#include "common/option.hpp"

struct CameraResults {
    ff::FFlist<FFCameraResult> list{};
    CameraResults() = default;
    CameraResults(const CameraResults&) = delete;
    CameraResults& operator=(const CameraResults&) = delete;
    ~CameraResults() {
        for (uint32_t i = 0; i < list.length; ++i) {
            FFCameraResult* camera = list.get(i);
            ffStrbufDestroy(&camera->name);
            ffStrbufDestroy(&camera->vendor);
            ffStrbufDestroy(&camera->id);
            ffStrbufDestroy(&camera->colorspace);
        }
        list.destroy();
    }
};

static void printDevice(FFCameraOptions* options, const FFCameraResult* device, uint8_t index) {
    if (options->moduleArgs.outputFormat.length == 0) {
        ffPrintLogoAndKey(FF_MODULE_GET_DISPLAY_NAME(Camera), index, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT);

        ffStrbufWriteTo(&device->name, stdout);
        if (device->colorspace.length > 0) {
            fputs(" - ", stdout);
            ffStrbufWriteTo(&device->colorspace, stdout);
        }

        if (device->width > 0 && device->height > 0) {
            printf(" (%ux%u px)\n", (unsigned) device->width, (unsigned) device->height);
        } else {
            putchar('\n');
        }
    } else {
        const FFformatarg args[] = {
            ffFormatArg(device->name, "name"),
            ffFormatArg(device->vendor, "vendor"),
            ffFormatArg(device->colorspace, "colorspace"),
            ffFormatArg(device->id, "id"),
            ffFormatArg(device->width, "width"),
            ffFormatArg(device->height, "height"),
        };
        FF_PRINT_FORMAT_CHECKED(FF_MODULE_GET_DISPLAY_NAME(Camera), index, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, args);
    }
}

bool ffPrintCamera(FFCameraOptions* options) {
    CameraResults result;
    const char* error = ffDetectCamera(&result.list);

    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Camera), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "%s", error);
        return false;
    }

    if (result.list.length == 0) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Camera), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "No camera found");
        return false;
    }

    for (uint32_t i = 0; i < result.list.length; i++) {
        uint8_t index = (uint8_t) (result.list.length == 1 ? 0 : i + 1);
        printDevice(options, result.list.get(i), index);
    }

    return true;
}

void ffParseCameraJsonObject(FFCameraOptions* options, yyjson_val* module) {
    yyjson_val *key, *val;
    size_t idx, max;
    yyjson_obj_foreach (module, idx, max, key, val) {
        if (ffJsonConfigParseModuleArgs(key, val, &options->moduleArgs)) {
            continue;
        }

        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Camera), 0, &options->moduleArgs, FF_PRINT_TYPE_DEFAULT, "Unknown JSON key %s", unsafe_yyjson_get_str(key));
    }
}

[[gnu::cold]]
void ffGenerateCameraJsonConfig(FFCameraOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    ffJsonConfigGenerateModuleArgsConfig(doc, module, &options->moduleArgs);
}

bool ffGenerateCameraJsonResult([[maybe_unused]] FFCameraOptions* options, yyjson_mut_doc* doc, yyjson_mut_val* module) {
    CameraResults result;
    const char* error = ffDetectCamera(&result.list);

    if (error) {
        yyjson_mut_obj_add_str(doc, module, "error", error);
        return false;
    }

    yyjson_mut_val* arr = yyjson_mut_obj_add_arr(doc, module, "result");

    for (uint32_t i = 0; i < result.list.length; ++i) {
        const FFCameraResult* dev = result.list.get(i);
        yyjson_mut_val* obj = yyjson_mut_arr_add_obj(doc, arr);
        yyjson_mut_obj_add_strbuf(doc, obj, "name", &dev->name);
        yyjson_mut_obj_add_strbuf(doc, obj, "vendor", &dev->vendor);
        yyjson_mut_obj_add_strbuf(doc, obj, "colorSpace", &dev->colorspace);
        yyjson_mut_obj_add_strbuf(doc, obj, "id", &dev->id);
        yyjson_mut_obj_add_uint(doc, obj, "width", dev->width);
        yyjson_mut_obj_add_uint(doc, obj, "height", dev->height);
    }

    return true;
}

void ffInitCameraOptions(FFCameraOptions* options) {
    ffOptionInitModuleArg(&options->moduleArgs, "󰄀");
}

void ffDestroyCameraOptions(FFCameraOptions* options) {
    ffOptionDestroyModuleArg(&options->moduleArgs);
}

class CameraModuleOptions final : public FFModuleOptions {
public:
    CameraModuleOptions() { ffInitCameraOptions(&options); }
    ~CameraModuleOptions() { ffDestroyCameraOptions(&options); }

    void parseJsonObject(yyjson_val* module) override { ffParseCameraJsonObject(&options, module); }
    bool printModule() override { return ffPrintCamera(&options); }
    bool generateJsonResult(yyjson_mut_doc* doc, yyjson_mut_val* module) override {
        return ffGenerateCameraJsonResult(&options, doc, module);
    }
    void generateJsonConfig(yyjson_mut_doc* doc, yyjson_mut_val* module) override {
        ffGenerateCameraJsonConfig(&options, doc, module);
    }

private:
    FFCameraOptions options;
};

using CameraCallbacks = FFModuleOptionCallbacks<CameraModuleOptions>;

static FFModuleFormatArg cameraFormatArgs[] = {
    { "Device name", "name" },
    { "Vendor", "vendor" },
    { "Color space", "colorspace" },
    { "Identifier", "id" },
    { "Width (in px)", "width" },
    { "Height (in px)", "height" },
};

FFModuleBaseInfo ffCameraModuleInfo = {
    "Camera",
    "Print available cameras",
    {
        "Camera",
        "الكاميرا",
        "Kamera",
        "Kamera",
        "Cámara",
        "Kamera",
        "Caméra",
        "Cámara",
        "מצלמה",
        "Kamera",
        "Fotocamera",
        "カメラ",
        "카메라",
        "Kamera",
        "Câmera",
        "Камера",
        "Kamera",
        "Камера",
        "Máy ảnh",
        "摄像头",
        "攝像頭",
    },
    CameraCallbacks::init,
    CameraCallbacks::destroy,
    CameraCallbacks::parseJsonObject,
    CameraCallbacks::printModule,
    CameraCallbacks::generateJsonResult,
    CameraCallbacks::generateJsonConfig,
    {cameraFormatArgs, ARRAY_SIZE(cameraFormatArgs)},
    62,
};
