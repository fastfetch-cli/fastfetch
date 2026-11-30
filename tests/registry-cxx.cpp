#include "common/windows/registry.hpp"
#include "common/FFlist.hpp"

#include <stdio.h>
#include <utility>

template<typename T, typename = void>
struct CanReadRegistry : std::false_type {};
template<typename T>
struct CanReadRegistry<T, std::void_t<decltype(ffRegArg(std::declval<T>(), L"name"))>> : std::true_type {};

static_assert(CanReadRegistry<uint32_t&>::value && CanReadRegistry<FFstrbuf&>::value);
static_assert(CanReadRegistry<FFArgBuffer&>::value);
static_assert(!CanReadRegistry<uint32_t>::value && !CanReadRegistry<const uint32_t&>::value);
static_assert(!CanReadRegistry<volatile uint32_t&>::value && !CanReadRegistry<int32_t&>::value);
static_assert(!CanReadRegistry<char*&>::value && !CanReadRegistry<ff::FFlist<FFstrbuf>&>::value);

#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "line %d: %s\n", __LINE__, #expr); return 1; } } while (0)

int main() {
    FF_AUTO_CLOSE_FD HANDLE key = nullptr;
    CHECK(ffRegOpenKeyForRead(HKEY_LOCAL_MACHINE, L"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", &key, nullptr));
    FF_STRBUF_AUTO_DESTROY value = ffStrbufCreate();
    FFRegValueArg arg = ffRegArg(value, L"CurrentBuildNumber");
    CHECK(arg.type == FF_ARG_TYPE_STRBUF && arg.value == &value);
    CHECK(ffRegReadValue(key, &arg, nullptr) && value.length > 0);

    wchar_t raw[256];
    FFArgBuffer buffer = {raw, sizeof(raw)};
    arg = ffRegArg(buffer, L"CurrentBuildNumber");
    CHECK(arg.type == FF_ARG_TYPE_BUFFER && arg.value == &buffer);
    CHECK(ffRegReadValue(key, &arg, nullptr));
    CHECK(buffer.length >= sizeof(wchar_t) && raw[0] == (wchar_t) value.chars[0]);

    uint32_t number = 123;
    arg = ffRegArg(number, L"CurrentBuildNumber");
    FF_STRBUF_AUTO_DESTROY error = ffStrbufCreate();
    CHECK(!ffRegReadValue(key, &arg, &error) && number == 123 && error.length > 0);
    return 0;
}
