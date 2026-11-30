#include "common/option.hpp"

#include <stdio.h>

struct Prefix {
    virtual int marker() { return 7; }
};

struct TestOptions final : Prefix, FFModuleOptions {
    explicit TestOptions() { ++constructed; }
    ~TestOptions() { ++destroyed; }

    void prepare() override { ++calls; }
    void parseJsonObject(yyjson_val*) override { ++calls; }
    bool printModule() override { ++calls; return true; }
    bool generateJsonResult(yyjson_mut_doc*, yyjson_mut_val*) override { ++calls; return true; }
    void generateJsonConfig(yyjson_mut_doc*, yyjson_mut_val*) override { ++calls; }

    static int constructed;
    static int destroyed;
    int calls = 0;
};

int TestOptions::constructed = 0;
int TestOptions::destroyed = 0;

#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "line %d: %s\n", __LINE__, #expr); return 1; } } while (0)

int main() {
    alignas(uint64_t) uint8_t storage[FF_OPTION_MAX_SIZE];
    FFModuleOptions* base = ffConstructOptions<TestOptions>(storage);
    CHECK(base == ffOptionsFromStorage<TestOptions>(storage));
    CHECK(static_cast<void*>(base) != static_cast<void*>(storage));
    CHECK(TestOptions::constructed == 1 && TestOptions::destroyed == 0);
    base->parseJsonObject(nullptr);
    CHECK(base->printModule());
    CHECK(base->generateJsonResult(nullptr, nullptr));
    base->generateJsonConfig(nullptr, nullptr);
    CHECK(static_cast<TestOptions*>(base)->calls == 4);
    ffDestroyOptions<TestOptions>(base);
    CHECK(TestOptions::destroyed == 1);
    base = ffConstructOptions<TestOptions>(storage);
    CHECK(base == ffOptionsFromStorage<TestOptions>(storage));
    CHECK(TestOptions::constructed == 2 && TestOptions::destroyed == 1);
    ffDestroyOptions<TestOptions>(base);
    CHECK(TestOptions::destroyed == 2);

    using Callbacks = FFModuleOptionCallbacks<TestOptions>;
    Callbacks::init(storage);
    Callbacks::prepare(storage);
    Callbacks::parseJsonObject(storage, nullptr);
    CHECK(Callbacks::printModule(storage));
    CHECK(Callbacks::generateJsonResult(storage, nullptr, nullptr));
    Callbacks::generateJsonConfig(storage, nullptr, nullptr);
    CHECK(static_cast<TestOptions*>(ffOptionsFromStorage<TestOptions>(storage))->calls == 5);
    Callbacks::destroy(storage);
    CHECK(TestOptions::constructed == 3 && TestOptions::destroyed == 3);
    return 0;
}
