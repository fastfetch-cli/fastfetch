#ifdef FF_USE_SYSTEM_YYJSON
    #include <yyjson.h>
#else
    #include "3rdparty/yyjson/yyjson.h"
#endif

#if defined(_WIN32) && __cplusplus != 202002L
    #error "Windows C++ sources must use C++20"
#elif !defined(_WIN32) && __cplusplus != 201703L
    #error "Non-Windows C++ sources must use C++17"
#endif
#if defined(__cpp_exceptions) || defined(__EXCEPTIONS) || defined(__cpp_rtti) || defined(__GXX_RTTI)
    #error "C++ exceptions and RTTI must be disabled"
#endif

int main() {
    yyjson_doc* doc = yyjson_read("{}", 2, 0);
    if (!doc) {
        return 1;
    }
    yyjson_doc_free(doc);
    return 0;
}
