#pragma once

extern "C" {
#include "common/option.h"
}

#include <new>
#include <type_traits>

class FFModuleOptions {
public:
    FFModuleOptions() = default;
    FFModuleOptions(const FFModuleOptions&) = delete;
    FFModuleOptions& operator=(const FFModuleOptions&) = delete;

    virtual void prepare() {}
    virtual void parseJsonObject(yyjson_val* module) = 0;
    virtual bool printModule() = 0;
    virtual bool generateJsonResult(yyjson_mut_doc* doc, yyjson_mut_val* module) = 0;
    virtual void generateJsonConfig(yyjson_mut_doc* doc, yyjson_mut_val* module) = 0;

protected:
    ~FFModuleOptions() = default;
};

template<typename T>
FFModuleOptions* ffConstructOptions(void* storage) {
    static_assert(std::is_base_of_v<FFModuleOptions, T>, "option type must derive from FFModuleOptions");
    static_assert(sizeof(T) <= FF_OPTION_MAX_SIZE, "option type exceeds storage size");
    static_assert(alignof(T) <= alignof(uint64_t), "option type exceeds storage alignment");
    return ::new (storage) T();
}

template<typename T>
FFModuleOptions* ffOptionsFromStorage(void* storage) {
    static_assert(std::is_base_of_v<FFModuleOptions, T>);
    return std::launder(static_cast<T*>(storage));
}

template<typename T>
void ffDestroyOptions(FFModuleOptions* options) {
    static_assert(std::is_base_of_v<FFModuleOptions, T>);
    static_cast<T*>(options)->~T();
}

// Adapts the legacy storage-based C dispatcher until it can use C++ objects directly.
template<typename T>
struct FFModuleOptionCallbacks {
    static void init(void* storage) { (void) ffConstructOptions<T>(storage); }
    static void destroy(void* storage) { ffDestroyOptions<T>(ffOptionsFromStorage<T>(storage)); }
    static void prepare(void* storage) { ffOptionsFromStorage<T>(storage)->prepare(); }
    static void parseJsonObject(void* storage, yyjson_val* module) {
        ffOptionsFromStorage<T>(storage)->parseJsonObject(module);
    }
    static bool printModule(void* storage) { return ffOptionsFromStorage<T>(storage)->printModule(); }
    static bool generateJsonResult(void* storage, yyjson_mut_doc* doc, yyjson_mut_val* module) {
        return ffOptionsFromStorage<T>(storage)->generateJsonResult(doc, module);
    }
    static void generateJsonConfig(void* storage, yyjson_mut_doc* doc, yyjson_mut_val* module) {
        ffOptionsFromStorage<T>(storage)->generateJsonConfig(doc, module);
    }
};
