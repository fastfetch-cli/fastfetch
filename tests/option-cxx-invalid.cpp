#include "common/option.hpp"

#ifdef TEST_OVERALIGNED
struct alignas(alignof(uint64_t) * 2) InvalidOptions final : FFModuleOptions {
#else
struct InvalidOptions final : FFModuleOptions {
    char extra[FF_OPTION_MAX_SIZE];
#endif
    void parseJsonObject(yyjson_val*) override {}
    bool printModule() override { return true; }
    bool generateJsonResult(yyjson_mut_doc*, yyjson_mut_val*) override { return true; }
    void generateJsonConfig(yyjson_mut_doc*, yyjson_mut_val*) override {}
};

void constructInvalid(void* storage) {
    (void) ffConstructOptions<InvalidOptions>(storage);
}
