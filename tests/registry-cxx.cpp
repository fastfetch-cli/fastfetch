#include "common/windows/registry.hpp"
#include "common/FFlist.hpp"

#include <windows.h>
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
static_assert(!CanReadRegistry<char*&>::value && CanReadRegistry<ff::FFlist<FFstrbuf>&>::value);
static_assert(!CanReadRegistry<const ff::FFlist<FFstrbuf>&>::value);
static_assert(!CanReadRegistry<ff::FFlist<FFstrbuf>>::value && !CanReadRegistry<ff::FFlist<int>&>::value);

#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "line %d: %s\n", __LINE__, #expr); return 1; } } while (0)

static size_t failAllocationSize;
static bool allocationFailed;
static const void* watchedFree;
static bool watchedFreed;
static size_t watchAllocationSize;
static void* watchedTemporary;
static bool temporaryFreed;

extern "C" void* __real_malloc(size_t size);
extern "C" void* __wrap_malloc(size_t size) {
    if (failAllocationSize && size == failAllocationSize) {
        failAllocationSize = 0;
        allocationFailed = true;
        return nullptr;
    }
    void* result = __real_malloc(size);
    if (watchAllocationSize && size == watchAllocationSize) {
        watchAllocationSize = 0;
        watchedTemporary = result;
    }
    return result;
}

extern "C" void __real_free(void* ptr);
extern "C" void __wrap_free(void* ptr) {
    if (ptr && ptr == watchedFree) {
        watchedFree = nullptr;
        watchedFreed = true;
    }
    if (ptr && ptr == watchedTemporary) {
        watchedTemporary = nullptr;
        temporaryFreed = true;
    }
    __real_free(ptr);
}

struct TestKey {
    HKEY handle = nullptr;
    wchar_t path[128]{};
    bool created = false;

    bool create() {
        swprintf(path, ARRAY_SIZE(path), L"Software\\Fastfetch-CppRegistryTest-%lu-%llu",
            (unsigned long) GetCurrentProcessId(), (unsigned long long) GetTickCount64());
        DWORD disposition = 0;
        LONG status = RegCreateKeyExW(HKEY_CURRENT_USER, path, 0, nullptr, REG_OPTION_VOLATILE,
            KEY_READ | KEY_WRITE, nullptr, &handle, &disposition);
        created = status == ERROR_SUCCESS && disposition == REG_CREATED_NEW_KEY;
        return created;
    }

    bool close() {
        LONG status = handle ? RegCloseKey(handle) : ERROR_SUCCESS;
        handle = nullptr;
        if (created) {
            LONG deleted = RegDeleteKeyW(HKEY_CURRENT_USER, path);
            if (deleted != ERROR_SUCCESS)
                status = deleted;
            else
                created = false;
        }
        return status == ERROR_SUCCESS;
    }

    ~TestKey() {
        if (!close())
            fputs("Failed to remove temporary registry key\n", stderr);
    }
};

struct StringList {
    ff::FFlist<FFstrbuf> value{};
    ~StringList() {
        for (uint32_t i = 0; i < value.length; ++i)
            ffStrbufDestroy(value.get(i));
        value.destroy();
    }
};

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

    TestKey testKey;
    CHECK(testKey.create());
    const wchar_t strings[] = L"first\0\x4e2d\0";
    CHECK(RegSetValueExW(testKey.handle, L"Strings", 0, REG_MULTI_SZ,
        reinterpret_cast<const BYTE*>(strings), sizeof(strings)) == ERROR_SUCCESS);

    StringList list;
    FFstrbuf* old = list.value.add();
    CHECK(old);
    *old = ffStrbufCreateS("old");
    const FFRegValueArg listArg = ffRegArg(list.value, L"Strings");
    CHECK(listArg.type == FF_ARG_TYPE_CXX_STRBUF_LIST && listArg.value == &list.value);
    watchedFree = old->chars;
    watchedFreed = false;
    CHECK(ffRegReadValue(testKey.handle, &listArg, &error));
    CHECK(watchedFreed && list.value.length == 2);
    CHECK(ffStrbufEqualS(list.value.get(0), "first"));
    CHECK(ffStrbufEqualS(list.value.get(1), "\xe4\xb8\xad"));

    const FFRegValueArg mismatchArg = ffRegArg(list.value, L"CurrentBuildNumber");
    ffStrbufClear(&error);
    CHECK(!ffRegReadValue(key, &mismatchArg, &error));
    CHECK(error.length > 0 && list.value.length == 2 && ffStrbufEqualS(list.value.get(0), "first"));

    const size_t allocationSizes[] = {sizeof(strings), 6, FF_LIST_DEFAULT_ALLOC * sizeof(FFstrbuf), 4};
    for (size_t size : allocationSizes) {
        char* previous = list.value.get(0)->chars;
        watchedFree = previous;
        watchedFreed = false;
        watchAllocationSize = size == 4 ? 6 : 0;
        watchedTemporary = nullptr;
        temporaryFreed = false;
        failAllocationSize = size;
        allocationFailed = false;
        ffStrbufClear(&error);
        CHECK(!ffRegReadValue(testKey.handle, &listArg, &error));
        CHECK(allocationFailed && error.length > 0 && !watchedFreed);
        CHECK(list.value.length == 2 && list.value.get(0)->chars == previous);
        CHECK(ffStrbufEqualS(list.value.get(1), "\xe4\xb8\xad"));
        CHECK(size != 4 || temporaryFreed);
        watchedFree = nullptr;
    }

    const BYTE malformed[] = { 'x', 0, 'y' };
    CHECK(RegSetValueExW(testKey.handle, L"Strings", 0, REG_MULTI_SZ, malformed, sizeof(malformed)) == ERROR_SUCCESS);
    ffStrbufClear(&error);
    CHECK(!ffRegReadValue(testKey.handle, &listArg, &error));
    CHECK(error.length > 0 && list.value.length == 2 && ffStrbufEqualS(list.value.get(0), "first"));

    const wchar_t replacement[] = L"last\0\xd83d\xde00\0";
    CHECK(RegSetValueExW(testKey.handle, L"Strings", 0, REG_MULTI_SZ,
        reinterpret_cast<const BYTE*>(replacement), sizeof(replacement)) == ERROR_SUCCESS);
    const wchar_t wrongType[] = L"text";
    CHECK(RegSetValueExW(testKey.handle, L"Wrong", 0, REG_SZ,
        reinterpret_cast<const BYTE*>(wrongType), sizeof(wrongType)) == ERROR_SUCCESS);
    const FFRegValueArg mixedArgs[] = {listArg, ffRegArg(number, L"Wrong")};
    watchedFree = list.value.get(0)->chars;
    watchedFreed = false;
    ffStrbufClear(&error);
    CHECK(!ffRegReadValues(testKey.handle, ARRAY_SIZE(mixedArgs), mixedArgs, &error));
    CHECK(error.length > 0 && number == 123 && watchedFreed && list.value.length == 2);
    CHECK(ffStrbufEqualS(list.value.get(0), "last") && ffStrbufEqualS(list.value.get(1), "\xf0\x9f\x98\x80"));

    watchedFree = list.value.get(0)->chars;
    watchedFreed = false;
    CHECK(ffRegReadValues(testKey.handle, 1, &listArg, &error));
    CHECK(watchedFreed && list.value.length == 2 && ffStrbufEqualS(list.value.get(0), "last"));
    CHECK(ffStrbufEqualS(list.value.get(1), "\xf0\x9f\x98\x80"));

    const wchar_t unterminated[] = {L'x', L'y'};
    CHECK(RegSetValueExW(testKey.handle, L"Strings", 0, REG_MULTI_SZ,
        reinterpret_cast<const BYTE*>(unterminated), sizeof(unterminated)) == ERROR_SUCCESS);
    CHECK(ffRegReadValue(testKey.handle, &listArg, &error));
    CHECK(list.value.length == 1 && ffStrbufEqualS(list.value.get(0), "xy"));

    const wchar_t empty[] = L"\0";
    CHECK(RegSetValueExW(testKey.handle, L"Strings", 0, REG_MULTI_SZ,
        reinterpret_cast<const BYTE*>(empty), sizeof(empty)) == ERROR_SUCCESS);
    watchedFree = list.value.get(0)->chars;
    watchedFreed = false;
    CHECK(ffRegReadValue(testKey.handle, &listArg, &error) && list.value.length == 0 && watchedFreed);
    CHECK(testKey.close());
    return 0;
}
