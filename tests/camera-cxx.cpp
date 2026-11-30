extern "C" {
#include "fastfetch.h"
#include "modules/camera/camera.h"
}
#include "detection/camera/camera.h"

enum class Detection { Devices, Empty, Error, PartialError };
static Detection detection;
static void* ownedName;
static unsigned freedNames;

extern "C" void __real_free(void* ptr);
extern "C" void __wrap_free(void* ptr) {
    if (ptr && ptr == ownedName) {
        ownedName = nullptr;
        ++freedNames;
    }
    __real_free(ptr);
}
extern "C" const char* __wrap_ffDetectCamera(ff::FFlist<FFCameraResult>* result) {
    if (detection == Detection::Error)
        return "Camera test error";
    if (detection == Detection::Empty)
        return nullptr;

    FFCameraResult* camera = result->add();
    if (!camera)
        return "Failed to allocate camera list";
    camera->name = detection == Detection::PartialError
        ? ffStrbufCreateS("Test Camera") : ffStrbufCreateStatic("Test Camera");
    camera->vendor = ffStrbufCreateStatic("Test Vendor");
    camera->id = ffStrbufCreateStatic("test-id");
    camera->colorspace = ffStrbufCreateStatic("sRGB");
    camera->width = 1920;
    camera->height = 1080;
    if (detection == Detection::PartialError) {
        if (!camera->name.allocated)
            return "Failed to allocate test name";
        ownedName = camera->name.chars;
        return "Camera test error";
    }
    return nullptr;
}

struct Options {
    alignas(uint64_t) uint8_t storage[FF_OPTION_MAX_SIZE];
    Options() { ffCameraModuleInfo.initOptions(storage); }
    ~Options() { ffCameraModuleInfo.destroyOptions(storage); }
};

struct MutableDoc {
    yyjson_mut_doc* doc = yyjson_mut_doc_new(nullptr);
    ~MutableDoc() { yyjson_mut_doc_free(doc); }
};

static bool equalJsonString(yyjson_mut_val* value, const char* expected) {
    const char* actual = yyjson_mut_get_str(value);
    return actual && strcmp(actual, expected) == 0;
}

int main(int argc, char** argv) {
    if (argc > 1 && strcmp(argv[1], "--empty") == 0)
        detection = Detection::Empty;
    else if (argc > 1 && strcmp(argv[1], "--error") == 0)
        detection = Detection::Error;
    else if (argc > 1 && strcmp(argv[1], "--partial-error") == 0)
        detection = Detection::PartialError;

    instance.config.display.pipe = true;
    instance.config.display.keyType = FF_MODULE_KEY_TYPE_NONE;
    instance.config.display.showErrors = true;

    Options options;
    const char* format = "{name}|{vendor}|{colorspace}|{id}|{width}x{height}";
    const char* json = R"({"format":"{name}|{vendor}|{colorspace}|{id}|{width}x{height}"})";
    yyjson_doc* config = yyjson_read(json, strlen(json), 0);
    if (!config) {
        fputs("Failed to parse Camera test configuration\n", stderr);
        return 1;
    }
    ffCameraModuleInfo.parseJsonObject(options.storage, yyjson_doc_get_root(config));
    yyjson_doc_free(config);

    MutableDoc doc;
    if (!doc.doc) {
        fputs("Failed to create Camera test document\n", stderr);
        return 1;
    }
    yyjson_mut_val* configObj = yyjson_mut_obj(doc.doc);
    yyjson_mut_val* resultObj = yyjson_mut_obj(doc.doc);
    if (!configObj || !resultObj) {
        fputs("Failed to create Camera test objects\n", stderr);
        return 1;
    }
    ffCameraModuleInfo.generateJsonConfig(options.storage, doc.doc, configObj);
    if (!equalJsonString(yyjson_mut_obj_get(configObj, "format"), format)) {
        fputs("Incorrect generated Camera configuration\n", stderr);
        return 1;
    }

    bool jsonSuccess = ffCameraModuleInfo.generateJsonResult(options.storage, doc.doc, resultObj);
    yyjson_mut_val* results = yyjson_mut_obj_get(resultObj, "result");
    if (detection == Detection::Error || detection == Detection::PartialError) {
        if (jsonSuccess || !equalJsonString(yyjson_mut_obj_get(resultObj, "error"), "Camera test error")) {
            fputs("Incorrect Camera JSON error\n", stderr);
            return 1;
        }
        if (detection == Detection::PartialError && (ownedName || freedNames != 1)) {
            fputs("Camera JSON did not release a partial result\n", stderr);
            return 1;
        }
    } else if (!jsonSuccess || !yyjson_mut_is_arr(results) ||
               yyjson_mut_arr_size(results) != (detection == Detection::Devices ? 1u : 0u)) {
        fputs("Incorrect Camera JSON result count\n", stderr);
        return 1;
    } else if (detection == Detection::Devices) {
        yyjson_mut_val* camera = yyjson_mut_arr_get(results, 0);
        if (!equalJsonString(yyjson_mut_obj_get(camera, "name"), "Test Camera") ||
            !equalJsonString(yyjson_mut_obj_get(camera, "vendor"), "Test Vendor") ||
            !equalJsonString(yyjson_mut_obj_get(camera, "colorSpace"), "sRGB") ||
            !equalJsonString(yyjson_mut_obj_get(camera, "id"), "test-id") ||
            yyjson_mut_get_uint(yyjson_mut_obj_get(camera, "width")) != 1920 ||
            yyjson_mut_get_uint(yyjson_mut_obj_get(camera, "height")) != 1080) {
            fputs("Incorrect Camera JSON device\n", stderr);
            return 1;
        }
    }

    bool success = ffCameraModuleInfo.printModule(options.storage);
    if (detection == Detection::PartialError && (ownedName || freedNames != 2)) {
        fputs("Camera printing did not release a partial result\n", stderr);
        return 1;
    }
    return success == (detection == Detection::Devices) ? 0 : 1;
}
