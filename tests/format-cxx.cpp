#include "common/format.hpp"
#include "common/FFlist.hpp"

extern "C" {
#include "fastfetch.h"
#if FF_HAVE_LUA
const char* ffLuaLoadState(void);
#endif
}

#include <stdio.h>
#include <utility>

template<typename T, typename = void>
struct CanFormat : std::false_type {};
template<typename T>
struct CanFormat<T, std::void_t<decltype(ffFormatArg(std::declval<T>(), "name"))>> : std::true_type {};

template<typename T, typename = void>
struct CanCount : std::false_type {};
template<typename T>
struct CanCount<T, std::void_t<decltype(ff::detail::arraySizeType(std::declval<T>()))>> : std::true_type {};

static_assert(CanFormat<uint32_t&>::value && CanFormat<const uint32_t&>::value);
static_assert(CanFormat<char*>::value && CanFormat<const char(&)[4]>::value);
static_assert(!CanFormat<uint32_t>::value && !CanFormat<volatile uint32_t&>::value);
static_assert(!CanFormat<short&>::value && !CanFormat<std::nullptr_t>::value);
static_assert(!CanFormat<ff::FFlist<FFstrbuf>&>::value);
static_assert(CanFormat<FFFormatListView&>::value && CanFormat<const FFFormatListView&>::value);
static_assert(!CanFormat<FFFormatListView>::value);
static_assert(!std::is_constructible_v<FFFormatListView, ff::FFlist<FFstrbuf>&&>);
static_assert(!std::is_constructible_v<FFFormatListView, ff::FFlist<int>&>);
static_assert(!std::is_copy_constructible_v<FFFormatListView>);
static_assert(CanCount<int(&)[3]>::value && !CanCount<int*>::value);

#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "line %d: %s\n", __LINE__, #expr); return 1; } } while (0)

static const char* countedString(int& calls) {
    ++calls;
    return "example";
}

struct StringList {
    ff::FFlist<FFstrbuf> value{};
    ~StringList() { value.destroy(); }
};

int main(int argc, char** argv) {
    bool testLua = argc > 1 && strcmp(argv[1], "--lua") == 0;
    if (testLua) {
#if FF_HAVE_LUA
        if (const char* error = ffLuaLoadState()) {
            fprintf(stderr, "Lua initialization failed: %s\n", error);
            return strncmp(error, "dlopen(", 7) == 0 ? 77 : 1;
        }
#else
        fputs("Lua support is not enabled\n", stderr);
        return 77;
#endif
    }

    uint32_t u32 = 42;
    uint64_t u64 = 123;
    uint16_t u16 = 16;
    uint8_t u8 = 8;
    int32_t i32 = -7;
    float f = 1.5f;
    double d = 2.5;
    bool b = true;
    const uint32_t constant = 9;
    FFstrbuf str = ffStrbufCreateStatic("buffer");
    FFArgBuffer buffer = {nullptr, 3};
    char mutableString[] = "mutable";
    int calls = 0;

    const FFformatarg args[] = {
        ffFormatArg(u32, "u32"), ffFormatArg(u64, "u64"),
        ffFormatArg(u16, "u16"), ffFormatArg(u8, "u8"),
        ffFormatArg(i32, "i32"), ffFormatArg(f, "float"),
        ffFormatArg(d, "double"), ffFormatArg(b, "bool"),
        ffFormatArg(constant, "constant"), ffFormatArg(str, "str"),
        ffFormatArg(buffer, "buffer"), ffFormatArg(mutableString, "mutable"),
        ffFormatArg(countedString(calls), "string"), ffFormatArg("literal", "literal"),
    };
    const FFArgType types[] = {
        FF_ARG_TYPE_UINT, FF_ARG_TYPE_UINT64, FF_ARG_TYPE_UINT16, FF_ARG_TYPE_UINT8,
        FF_ARG_TYPE_INT, FF_ARG_TYPE_FLOAT, FF_ARG_TYPE_DOUBLE, FF_ARG_TYPE_BOOL,
        FF_ARG_TYPE_UINT, FF_ARG_TYPE_STRBUF, FF_ARG_TYPE_BUFFER, FF_ARG_TYPE_STRING,
        FF_ARG_TYPE_STRING, FF_ARG_TYPE_STRING,
    };
    CHECK(calls == 1 && ARRAY_SIZE(args) == ARRAY_SIZE(types));
    for (uint32_t i = 0; i < ARRAY_SIZE(args); ++i)
        CHECK(args[i].type == types[i]);
    CHECK(args[0].value == &u32 && args[8].value == &constant);
    CHECK(args[9].value == &str && args[10].value == &buffer);
    CHECK(args[11].value == mutableString);
    uint32_t numbers[] = {7, 8};
    int numberIndex = 0;
    FFformatarg numberArg = ffFormatArg(numbers[numberIndex++], "number");
    CHECK(numberIndex == 1 && numberArg.value == &numbers[0]);

    instance.config.display.pipe = true;
    FF_STRBUF_AUTO_DESTROY output = ffStrbufCreate();
    const FFstrbuf format = ffStrbufCreateStatic("{u32}|{string}|{str}|{bool}|{i32}");
    CHECK(ffParseFormatString(&output, &format, ARRAY_SIZE(args), args));
    CHECK(ffStrbufEqualS(&output, "42|example|buffer|true|-7"));
    ffStrbufClear(&output);
    ffFormatAppendFormatArg(&output, &args[10]);
    CHECK(ffStrbufEqualS(&output, "buffer(3 bytes)"));
    ffStrbufClear(&output);
    const FFstrbuf singleFormat = ffStrbufCreateStatic("{u32}");
    const FFformatarg nestedArgs[1][1] = {{ffFormatArg(u32, "u32")}};
    int index = 0;
    CHECK(ARRAY_SIZE(nestedArgs[index++]) == 1 && index == 0);
    FF_PARSE_FORMAT_STRING_CHECKED(&output, &singleFormat, nestedArgs[index++])
    CHECK(index == 1 && ffStrbufEqualS(&output, "42"));

    StringList strings;
    {
        const FFFormatListView emptyView(strings.value);
        const FFformatarg emptyArg = ffFormatArg(emptyView, "types");
        const FFstrbuf conditional = ffStrbufCreateStatic("{?types}set{?}{/types}empty{/}");
        ffStrbufClear(&output);
        CHECK(ffParseFormatString(&output, &conditional, 1, &emptyArg));
        CHECK(ffStrbufEqualS(&output, "empty"));
        ffStrbufClear(&output);
        ffFormatAppendFormatArg(&output, &emptyArg);
        CHECK(output.length == 0);
#if FF_HAVE_LUA
        if (testLua) {
            const FFstrbuf emptyLua = ffStrbufCreateStatic("lua:local a = ...; return #a.types");
            CHECK(ffParseFormatString(&output, &emptyLua, 1, &emptyArg));
            CHECK(ffStrbufEqualS(&output, "0"));
        }
#endif
    }

    FFstrbuf* item = strings.value.add();
    CHECK(item);
    ffStrbufInitStatic(item, "first");
    item = strings.value.add();
    CHECK(item);
    ffStrbufInitStatic(item, "second");
    const FFFormatListView listView(strings.value);
    const FFformatarg listArg = ffFormatArg(listView, "types");
    const FFstrbuf listFormat = ffStrbufCreateStatic("{?types}set: {?}{types}");
    ffStrbufClear(&output);
    CHECK(ffParseFormatString(&output, &listFormat, 1, &listArg));
    CHECK(ffStrbufEqualS(&output, "set: first, second"));

#if FF_HAVE_LUA
    if (testLua) {
        const FFstrbuf luaFormat = ffStrbufCreateStatic("lua:local a = ...; return a.types[1] .. '|' .. a.types[2]");
        ffStrbufClear(&output);
        CHECK(ffParseFormatString(&output, &luaFormat, 1, &listArg));
        CHECK(ffStrbufEqualS(&output, "first|second"));
    }
#endif
    return 0;
}
