#import <Foundation/Foundation.h>

#if __cplusplus != 201703L
    #error "Migrated Objective-C++ sources must use C++17"
#endif
#if defined(__cpp_exceptions) || defined(__EXCEPTIONS) || defined(__cpp_rtti) || defined(__GXX_RTTI)
    #error "C++ exceptions and RTTI must be disabled"
#endif
#if !__has_feature(objc_arc)
    #error "Objective-C++ sources must use ARC"
#endif

int main() {
    @autoreleasepool {
        NSString* value = @"fastfetch";
        return value.length == 9 ? 0 : 1;
    }
}
