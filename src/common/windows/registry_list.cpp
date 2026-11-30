extern "C" {
#include "common/windows/registry_internal.h"
#include "common/debug.h"
}

#include "common/FFlist.hpp"

namespace {

struct StringList {
    ff::FFlist<FFstrbuf> value{};

    ~StringList() {
        for (uint32_t i = 0; i < value.length; ++i)
            ffStrbufDestroy(value.get(i));
        value.destroy();
    }
};

bool fail(FFstrbuf* error, const char* message) {
    FF_DEBUG("%s", message);
    if (error)
        ffStrbufAppendS(error, message);
    return false;
}

}

extern "C" bool ffRegSetCxxStringList(void* destination, const void* data, uint32_t size, FFstrbuf* error) {
    if (!destination || (size && !data))
        return fail(error, "REG_MULTI_SZ destination or data is null");
    if (size % sizeof(wchar_t) != 0)
        return fail(error, "REG_MULTI_SZ has an incomplete UTF-16 code unit");

    FF_AUTO_FREE wchar_t* wide = nullptr;
    if (size) {
        wide = static_cast<wchar_t*>(malloc(size));
        if (!wide)
            return fail(error, "REG_MULTI_SZ allocation failed");
        memcpy(wide, data, size);
    }

    StringList result;
    const uint32_t count = size / sizeof(wchar_t);
    for (uint32_t pos = 0; pos < count && wide[pos];) {
        uint32_t end = pos;
        while (end < count && wide[end])
            ++end;

        ULONG bytes = 0;
        (void) RtlUnicodeToUTF8N(nullptr, 0, &bytes, wide + pos, (end - pos) * sizeof(wchar_t));
        if (!bytes || bytes == UINT32_MAX)
            return fail(error, "REG_MULTI_SZ UTF-16 conversion failed");

        FF_AUTO_FREE char* chars = static_cast<char*>(malloc((size_t) bytes + 1));
        if (!chars)
            return fail(error, "REG_MULTI_SZ string allocation failed");
        ULONG written = 0;
        NTSTATUS status = RtlUnicodeToUTF8N(chars, bytes, &written, wide + pos, (end - pos) * sizeof(wchar_t));
        if (!NT_SUCCESS(status) || written > bytes)
            return fail(error, "REG_MULTI_SZ UTF-16 conversion failed");
        chars[written] = '\0';

        FFstrbuf* item = result.value.add();
        if (!item)
            return fail(error, "REG_MULTI_SZ list allocation failed");
        *item = FFstrbuf{bytes + 1, written, chars};
        chars = nullptr;
        pos = end < count ? end + 1 : end;
    }

    auto& output = *static_cast<ff::FFlist<FFstrbuf>*>(destination);
    for (uint32_t i = 0; i < output.length; ++i)
        ffStrbufDestroy(output.get(i));
    output.destroy();
    output.initMove(result.value);
    return true;
}
