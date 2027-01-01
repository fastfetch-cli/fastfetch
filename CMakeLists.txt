cmake_minimum_required(VERSION 3.21.0) # C_STANDARD C17 and C23

project(fastfetch
    VERSION 2.74.0
    LANGUAGES C
    DESCRIPTION "Fast neofetch-like system information tool"
    HOMEPAGE_URL "https://github.com/fastfetch-cli/fastfetch"
)

set(PROJECT_LICENSE "MIT license")

string(TOLOWER "${CMAKE_SYSTEM_PROCESSOR}" CMAKE_SYSTEM_PROCESSOR)
if(CMAKE_SYSTEM_PROCESSOR STREQUAL "x86_64")
    set(CMAKE_SYSTEM_PROCESSOR "amd64")
elseif(CMAKE_SYSTEM_PROCESSOR STREQUAL "arm64")
    set(CMAKE_SYSTEM_PROCESSOR "aarch64")
endif()
message(STATUS "Build for system processor: ${CMAKE_SYSTEM_PROCESSOR}")

###################
# Target Platform #
###################
if(ANDROID)
    set(LINUX FALSE)
elseif(OHOS OR "${CMAKE_SYSTEM_NAME}" STREQUAL "OHOS")
    set(OHOS TRUE CACHE BOOL "..." FORCE) # OHOS means HarmonyOS / OpenHarmony, not a Linux distro
    set(LINUX FALSE)
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "Linux")
    set(LINUX TRUE CACHE BOOL "..." FORCE) # LINUX means GNU/Linux, not just the kernel
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "FreeBSD")
    set(FreeBSD TRUE CACHE BOOL "..." FORCE)
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "OpenBSD")
    set(OpenBSD TRUE CACHE BOOL "..." FORCE)
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "MidnightBSD")
    set(FreeBSD TRUE CACHE BOOL "..." FORCE)
    set(MidnightBSD TRUE CACHE BOOL "..." FORCE)
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "NetBSD")
    set(NetBSD TRUE CACHE BOOL "..." FORCE)
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "DragonFly")
    set(FreeBSD TRUE CACHE BOOL "..." FORCE)
    set(DragonFly TRUE CACHE BOOL "..." FORCE)
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "SunOS")
    set(SunOS TRUE CACHE BOOL "..." FORCE)
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "Haiku")
    set(Haiku TRUE CACHE BOOL "..." FORCE)
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "GNU")
    set(GNU TRUE CACHE BOOL "..." FORCE)
elseif("${CMAKE_SYSTEM_NAME}" STREQUAL "AIX")
    set(AIX TRUE CACHE BOOL "..." FORCE)
elseif(APPLE)
    # iOS, iPadOS and tvOS share one SDK layout and are all built from the `iOS` block below. The SDK
    # is asked rather than CMAKE_SYSTEM_NAME: that is only iOS / tvOS when CMake drives the cross build
    # itself, while the toolchains jailbroken devices are actually built with (Procursus, Theos, clang
    # on the device) select the platform by compiler flags alone and leave it at Darwin.
    include(CheckCSourceCompiles)
    # TARGET_OS_VISION (added in Xcode 15) is not defined in older SDKs. Clang 16 diagnoses uses of
    # undefined TARGET_OS_* macros as errors by default, so normalize them before testing.
    check_c_source_compiles("#include <TargetConditionals.h>\n#ifndef TARGET_OS_MACCATALYST\n#define TARGET_OS_MACCATALYST 0\n#endif\n#ifndef TARGET_OS_WATCH\n#define TARGET_OS_WATCH 0\n#endif\n#ifndef TARGET_OS_VISION\n#define TARGET_OS_VISION 0\n#endif\n#if !TARGET_OS_IPHONE || TARGET_OS_MACCATALYST || TARGET_OS_WATCH || TARGET_OS_VISION\n#error\n#endif\nint main(void){return 0;}" FF_TARGET_OS_IPHONE)
    if(FF_TARGET_OS_IPHONE)
        set(iOS TRUE CACHE BOOL "..." FORCE)
        set(CMAKE_MACOSX_BUNDLE OFF) # CMake makes every iOS / tvOS executable an .app by default
        check_c_source_compiles("#include <TargetConditionals.h>\n#if !TARGET_OS_TV\n#error\n#endif\nint main(void){return 0;}" FF_TARGET_OS_TV)
        if(FF_TARGET_OS_TV)
            set(tvOS TRUE CACHE BOOL "..." FORCE)
        endif()
        # Without an explicit target the SDK's own version is used, producing binaries that
        # only run on the newest release instead of on the devices the platform supports.
        if(CMAKE_SYSTEM_NAME STREQUAL "Darwin")
            # A toolchain that leaves CMAKE_SYSTEM_NAME at Darwin (the on-device Procursus clang
            # targets iOS by default) makes CMake treat the build as macOS and turn
            # CMAKE_OSX_DEPLOYMENT_TARGET into `-mmacosx-version-min`, overriding the compiler's
            # iOS target and making clang check availability against macOS. Pass the iOS / tvOS
            # version flag to the driver directly instead.
            if(NOT FF_IOS_DEPLOYMENT_TARGET)
                if(CMAKE_OSX_DEPLOYMENT_TARGET)
                    set(FF_IOS_DEPLOYMENT_TARGET "${CMAKE_OSX_DEPLOYMENT_TARGET}")
                else()
                    set(FF_IOS_DEPLOYMENT_TARGET "13.0")
                endif()
                set(FF_IOS_DEPLOYMENT_TARGET "${FF_IOS_DEPLOYMENT_TARGET}" CACHE STRING "Minimum iOS / tvOS deployment target")
            endif()
            unset(CMAKE_OSX_DEPLOYMENT_TARGET CACHE)
            unset(CMAKE_OSX_DEPLOYMENT_TARGET)
            set(_FF_VERSION_MIN_FLAG "-miphoneos-version-min")
            if(tvOS)
                set(_FF_VERSION_MIN_FLAG "-mtvos-version-min")
            endif()
            string(APPEND CMAKE_C_FLAGS " ${_FF_VERSION_MIN_FLAG}=${FF_IOS_DEPLOYMENT_TARGET}")
            string(APPEND CMAKE_CXX_FLAGS " ${_FF_VERSION_MIN_FLAG}=${FF_IOS_DEPLOYMENT_TARGET}")
            string(APPEND CMAKE_EXE_LINKER_FLAGS " ${_FF_VERSION_MIN_FLAG}=${FF_IOS_DEPLOYMENT_TARGET}")
            string(APPEND CMAKE_SHARED_LINKER_FLAGS " ${_FF_VERSION_MIN_FLAG}=${FF_IOS_DEPLOYMENT_TARGET}")
            string(APPEND CMAKE_MODULE_LINKER_FLAGS " ${_FF_VERSION_MIN_FLAG}=${FF_IOS_DEPLOYMENT_TARGET}")
            unset(_FF_VERSION_MIN_FLAG)
        elseif(NOT CMAKE_OSX_DEPLOYMENT_TARGET)
            set(CMAKE_OSX_DEPLOYMENT_TARGET "13.0" CACHE STRING "Minimum iOS / tvOS deployment target" FORCE)
        endif()
    endif()
elseif(NOT WIN32)
    message(FATAL_ERROR "Unsupported platform: ${CMAKE_SYSTEM_NAME}")
endif()

#############################
# Compile time dependencies #
#############################

set(THREADS_PREFER_PTHREAD_FLAG NOT WIN32)
find_package(Threads)

find_package(PkgConfig)
if(NOT PKG_CONFIG_FOUND)
    message(WARNING "pkg-config not found, library detection might be limited")
endif()

include(CheckIncludeFile)
include(CheckFunctionExists)
include(CheckSymbolExists)

if(LINUX)
    CHECK_INCLUDE_FILE("linux/version.h" HAVE_LINUX_VERSION_H)
    if(NOT HAVE_LINUX_VERSION_H)
        message(FATAL_ERROR "Linux headers (linux/version.h) not found! Please install linux-headers package.")
    endif()
endif()

#####################
# Configure options #
#####################

include(CMakeDependentOption)

cmake_dependent_option(ENABLE_VULKAN "Enable vulkan" ON "LINUX OR APPLE OR FreeBSD OR OpenBSD OR NetBSD OR WIN32 OR ANDROID OR OHOS OR SunOS OR Haiku OR GNU" OFF)
cmake_dependent_option(ENABLE_WAYLAND "Enable wayland-client" ON "ANDROID OR LINUX OR FreeBSD OR OpenBSD OR NetBSD" OFF)
cmake_dependent_option(ENABLE_XCB_RANDR "Enable xcb-randr" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR ANDROID OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_XRANDR "Enable xrandr" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR ANDROID OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_DRM "Enable libdrm" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_VADRM "Enable libva-drm" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_VAX11 "Enable libva-x11" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_VDPAU "Enable vdpau" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_GIO "Enable gio-2.0" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR ANDROID OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_DCONF "Enable dconf" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR ANDROID OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_EET "Enable eet" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR ANDROID OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_DBUS "Enable dbus-1" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR ANDROID OR SunOS OR Haiku OR GNU" OFF)
cmake_dependent_option(ENABLE_SQLITE3 "Enable sqlite3" ON "LINUX OR FreeBSD OR APPLE OR OpenBSD OR NetBSD OR SunOS OR GNU OR AIX" OFF)
cmake_dependent_option(ENABLE_RPM "Enable rpm" ON "LINUX OR GNU" OFF)
cmake_dependent_option(ENABLE_EGL "Enable egl" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR ANDROID OR OHOS OR WIN32 OR SunOS OR Haiku OR GNU" OFF)
cmake_dependent_option(ENABLE_GLX "Enable glx" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR ANDROID OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_OPENCL "Enable opencl" ON "LINUX OR FreeBSD OR OpenBSD OR NetBSD OR WIN32 OR ANDROID OR OHOS OR SunOS OR Haiku OR GNU" OFF)
cmake_dependent_option(ENABLE_FREETYPE "Enable freetype" ON "ANDROID" OFF)
cmake_dependent_option(ENABLE_ELF "Enable libelf" ON "LINUX OR ANDROID OR OHOS OR DragonFly OR Haiku OR GNU" OFF)
cmake_dependent_option(ENABLE_THREADS "Enable multithreading" ON "Threads_FOUND" OFF)

option(ENABLE_IMAGE_LOGO "Enable image logos (sixel / kitty / iTerm / chafa)" ON)
# The four below are declared outside the guard on purpose. `cmake_dependent_option` is a macro: when
# the condition is false it is never expanded, so nothing rewrites the value already sitting in
# CMakeCache.txt, and `cmake -DENABLE_IMAGE_LOGO=OFF .` in an existing build directory would leave
# ENABLE_SIXEL=ON behind -- sixel and chafa would still be compiled and linked while image.c, the
# only file that uses them, is not. The condition does the disabling instead: it is the fourth
# argument's job, and it keeps the option visible and settable in cmake-gui either way.
cmake_dependent_option(ENABLE_IMAGEMAGICK7 "Enable imagemagick 7" ON "ENABLE_IMAGE_LOGO;LINUX OR FreeBSD OR OpenBSD OR NetBSD OR SunOS OR Haiku OR GNU" OFF)
cmake_dependent_option(ENABLE_IMAGEMAGICK6 "Enable imagemagick 6" ON "ENABLE_IMAGE_LOGO;LINUX OR FreeBSD OR OpenBSD OR NetBSD OR SunOS OR GNU" OFF)
cmake_dependent_option(ENABLE_SIXEL "Enable sixel logo output via the embedded libsixel encoder (Windows, macOS and Android; replaces ImageMagick's SIXEL coder)" ON "ENABLE_IMAGE_LOGO;WIN32 OR APPLE OR ANDROID" OFF)
cmake_dependent_option(ENABLE_CHAFA "Enable chafa" ON "ENABLE_IMAGE_LOGO;ENABLE_IMAGEMAGICK6 OR ENABLE_IMAGEMAGICK7 OR WIN32 OR APPLE OR ANDROID" OFF)

option(ENABLE_ZLIB "Enable zlib" ON)
option(ENABLE_SYSTEM_YYJSON "Use system provided (instead of fastfetch embedded) yyjson library" OFF)
option(ENABLE_ASAN "Build fastfetch with ASAN (address sanitizer)" OFF)
option(ENABLE_TRACER "Build fastfetch with function tracing" OFF)
option(ENABLE_LTO "Enable link-time optimization in release mode if supported" ON)
# fast-math assumes no NaN/Infinity: project code must not use or produce them
option(ENABLE_FAST_MATH "Enable -ffast-math compiler optimizations (project code must not use or produce NaN/Infinity)" OFF)
option(BUILD_FLASHFETCH "Build flashfetch" ON) # Also build the flashfetch binary
option(BUILD_TESTS "Build tests" OFF) # Also create test executables
option(SET_TWEAK "Add tweak to project version" ON) # This is set to off by github actions for release builds
option(IS_MUSL "Build with musl libc" OFF) # Used by Github Actions
option(INSTALL_LICENSE "Install license into /usr/share/licenses" ON)
option(ENABLE_EMBEDDED_PCIIDS "Embed pci.ids into fastfetch, requires `python`" OFF)
option(ENABLE_EMBEDDED_AMDGPUIDS "Embed amdgpu.ids into fastfetch, requires `python`" OFF)
option(ENABLE_WORDEXP "Enable using of wordexp(3) if available, instead of glob(3)" ON)
option(ENABLE_LUA "Enable lua scripting for format strings" ON)
option(ENABLE_LIBZFS "Enable libzfs" ON)
option(ENABLE_WCWIDTH "Detect wide-width characters with wcwidth when calculating logo and separator width. Disable for a smaller and slightly faster build, but logos containing CJK/emoji may be measured too narrow and render incorrectly. Such usecases are uncommon." ON)
set(DEFAULT_STRUCTURE "Title:Separator:OS:Host:Kernel:Uptime:Packages:Shell:Display:DE:WM:WMTheme:Theme:Icons:Font:Cursor:Terminal:TerminalFont:CPU:GPU:Memory:Swap:Disk:LocalIp:Battery:PowerAdapter:Locale:Break:Colors" CACHE STRING "Default module structure for detection")
if(WIN32 AND NOT CMAKE_SYSTEM_PROCESSOR STREQUAL "aarch64")
    option(ENABLE_WIN81_COMPAT "Enable legacy Windows compatibility (Windows 8.1 and later; Windows 7 unsupported)" ON)
endif()
if(APPLE)
    option(ENABLE_APPLE_MEMSIZE_USABLE "Use usable memory size as total memory size in Memory module, to match other systems" OFF)
endif()

# A module is a directory `src/modules/<module>/` that contains `<module>.c`.
# Globbing the sources rather than the directories skips empty directories and
# other leftovers, and makes `CONFIGURE_DEPENDS` react to added or removed sources.
file(GLOB FF_MODULE_SRCS CONFIGURE_DEPENDS RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}/src/modules" "${CMAKE_CURRENT_SOURCE_DIR}/src/modules/*/*.c")
set(FF_MODULE_DIRS "")
set(FF_MODULE_SRC_DIRS "")
foreach(FF_MODULE_SRC ${FF_MODULE_SRCS})
    get_filename_component(FF_MODULE_DIR "${FF_MODULE_SRC}" DIRECTORY)
    get_filename_component(FF_MODULE_NAME "${FF_MODULE_SRC}" NAME_WE)
    if("${FF_MODULE_DIR}" STREQUAL "${FF_MODULE_NAME}")
        list(APPEND FF_MODULE_DIRS "${FF_MODULE_DIR}")
    endif()
    list(APPEND FF_MODULE_SRC_DIRS "${FF_MODULE_DIR}")
endforeach()
unset(FF_MODULE_SRCS)

# A directory of sources whose name no source carries registers no module at all, and nothing else
# in the build says so -- the module simply never appears. Reported rather than left to be noticed.
# Directories are compared rather than sources, so that a module which keeps helper sources next to
# its own `<module>.c` does not warn about every one of them.
list(REMOVE_DUPLICATES FF_MODULE_SRC_DIRS)
foreach(FF_MODULE_DIR ${FF_MODULE_SRC_DIRS})
    if(NOT FF_MODULE_DIR IN_LIST FF_MODULE_DIRS)
        message(WARNING "src/modules/${FF_MODULE_DIR}/ contains C sources but no ${FF_MODULE_DIR}.c, "
            "so no module is registered for it. A module directory must hold a source file named after it.")
    endif()
endforeach()
unset(FF_MODULE_SRC_DIRS)

foreach(FF_MODULE_DIR ${FF_MODULE_DIRS})
    string(TOUPPER "${FF_MODULE_DIR}" FF_MODULE_UPPER)
    option(MODULE_DISABLE_${FF_MODULE_UPPER} "Disable module ${FF_MODULE_DIR}" OFF)
endforeach()

set(BINARY_LINK_TYPE_OPTIONS dlopen dynamic static)
set(BINARY_LINK_TYPE dlopen CACHE STRING "How to link fastfetch")
set_property(CACHE BINARY_LINK_TYPE PROPERTY STRINGS ${BINARY_LINK_TYPE_OPTIONS})
if(NOT BINARY_LINK_TYPE IN_LIST BINARY_LINK_TYPE_OPTIONS)
    message(FATAL_ERROR "BINARY_LINK_TYPE must be one of ${BINARY_LINK_TYPE_OPTIONS}")
endif()

file(READ "${CMAKE_CURRENT_SOURCE_DIR}/src/modules/packages/option.h" PACKAGE_MANAGERS)
string(REGEX MATCHALL "FF_PACKAGES_FLAG_[A-Z]+_BIT" PACKAGE_MANAGERS "${PACKAGE_MANAGERS}")
string(REGEX REPLACE "FF_PACKAGES_FLAG_([A-Z]+)_BIT" "\\1" PACKAGE_MANAGERS "${PACKAGE_MANAGERS}")
list(SORT PACKAGE_MANAGERS)
foreach(package_manager ${PACKAGE_MANAGERS})
    if(package_manager STREQUAL "WINGET")
        option(PACKAGES_DISABLE_${package_manager} "Disable ${package_manager} package manager detection by default" ON)
    else()
        option(PACKAGES_DISABLE_${package_manager} "Disable ${package_manager} package manager detection by default" OFF)
    endif()
endforeach()
option(PACKAGES_REMOVE_DISABLED "Remove disabled package managers from the build entirely, instead of just skipping them at runtime" OFF)

if (LINUX)
    set(CUSTOM_PCI_IDS_PATH "" CACHE STRING "Custom path to file pci.ids, defaults to `/usr/share/hwdata/pci.ids`")
    set(CUSTOM_AMDGPU_IDS_PATH "" CACHE STRING "Custom path to file amdgpu.ids, defaults to `/usr/share/libdrm/amdgpu.ids`")
    set(CUSTOM_OS_RELEASE_PATH "" CACHE STRING "Custom path to file os-release, defaults to `/etc/os-release`")
endif()

####################
# Compiler options #
####################

if(NOT CMAKE_BUILD_TYPE)
    set(CMAKE_BUILD_TYPE RelWithDebInfo)
endif()

message(STATUS "Build type: ${CMAKE_BUILD_TYPE}")
if(ENABLE_THREADS)
    if(CMAKE_USE_WIN32_THREADS_INIT)
        message(STATUS "Threads type: Win32 thread")
    elseif(CMAKE_USE_PTHREADS_INIT)
        message(STATUS "Threads type: pthread")
    endif()
else()
    message(STATUS "Threads type: disabled")
endif()

set(WARNING_FLAGS "-Wall -Wextra -Wconversion -Werror=uninitialized -Werror=return-type -Werror=vla")

if(LINUX OR OHOS)
    if(OHOS)
        # OHOS uses musl on every architecture it supports
        set(IS_MUSL ON CACHE BOOL "Build with musl libc" FORCE)
    elseif(NOT IS_MUSL) # `NOT DEFINED IS_MUSL` doesn't work
        execute_process(
            COMMAND ${CMAKE_C_COMPILER} -print-file-name=libc.so
            OUTPUT_VARIABLE LIBC_PATH
            OUTPUT_STRIP_TRAILING_WHITESPACE
        )

        if(LIBC_PATH MATCHES "-musl")
            set(IS_MUSL ON CACHE BOOL "Build with musl libc" FORCE)
        endif()
    endif()

    if(IS_MUSL)
        message(STATUS "MUSL libc detected")
        # Silence ioctl related warnings
        set(WARNING_FLAGS "${WARNING_FLAGS} -Wno-sign-conversion")
    endif()
endif()

# Minimal compiler version supported: GCC 13 (2023-04-26), Clang 16 (2023-03-17)
# Most C23 features are allowed with noticeable exceptions of `constexpr` and `#embed`
# See https://cppreference.com/c/compiler_support/23 for detail
set(CMAKE_C_STANDARD 23)
set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} ${WARNING_FLAGS} -Werror=incompatible-pointer-types -Werror=implicit-function-declaration -Werror=int-conversion")

if(WIN32 OR Haiku)
    enable_language(CXX)
    if(WIN32)
        set(CMAKE_CXX_STANDARD 20)
    else()
        set(CMAKE_CXX_STANDARD 17)
    endif()
    set(CMAKE_CXX_FLAGS "${CMAKE_CXX_FLAGS} ${WARNING_FLAGS}")
endif()

if(WIN32)
    set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,--tsaware -Wl,--build-id")

    if(ENABLE_WIN81_COMPAT)
        set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,--subsystem,console,--major-os-version,6,--minor-os-version,3")
    else()
        set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,--subsystem,console,--major-os-version,10,--minor-os-version,0")
    endif()
elseif(APPLE AND CMAKE_C_COMPILER_ID MATCHES "Clang")
    set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -fobjc-arc")
endif()

set(FASTFETCH_FLAGS_DEBUG "-fno-omit-frame-pointer")
if(ENABLE_ASAN)
    message(STATUS "Address sanitizer enabled (DEBUG only)")
    set(FASTFETCH_FLAGS_DEBUG "${FASTFETCH_FLAGS_DEBUG} -fsanitize=address")
endif()
set(CMAKE_C_FLAGS_DEBUG "${CMAKE_C_FLAGS_DEBUG} ${FASTFETCH_FLAGS_DEBUG}")
set(CMAKE_EXE_LINKER_FLAGS_DEBUG "${CMAKE_EXE_LINKER_FLAGS_DEBUG} ${FASTFETCH_FLAGS_DEBUG} -fstack-protector-all -fno-delete-null-pointer-checks")
if(NOT WIN32)
    set(CMAKE_EXE_LINKER_FLAGS_DEBUG "${CMAKE_EXE_LINKER_FLAGS_DEBUG} -rdynamic")
endif()

if(ENABLE_LTO AND NOT CMAKE_BUILD_TYPE STREQUAL "Debug")
    message(STATUS "Enabling LTO")
    include(CheckIPOSupported)
    check_ipo_supported(RESULT IPO_SUPPORTED)
    if(IPO_SUPPORTED)
        set(CMAKE_INTERPROCEDURAL_OPTIMIZATION TRUE)
    endif()
endif()

if(ENABLE_FAST_MATH)
    message(STATUS "Enabling fast-math")
    set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -ffast-math")
    set(CMAKE_CXX_FLAGS "${CMAKE_CXX_FLAGS} -ffast-math")
endif()

# Release and MinSizeRel drop the symbol table and the unwind metadata; Debug and RelWithDebInfo keep
# both, so those stay fully debuggable. CMake does not strip MinSizeRel on its own.
if(CMAKE_BUILD_TYPE STREQUAL "Release" OR CMAKE_BUILD_TYPE STREQUAL "MinSizeRel")
    if(NOT APPLE) # ld: warning: -s is obsolete
        # The symbol table is dead weight: 437 KB (16%) of a MinGW build, 91 KB (3%) of a GCC build.
        set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,-s")
    endif()

    # Drops .eh_frame / .eh_frame_hdr on ELF (74 KB) and .pdata / .xdata on PE (26 KB). Every C++
    # translation unit here is built with -fno-exceptions -fno-rtti and no source file contains a
    # single try / catch, so no exception can ever unwind through these frames. The only loss is
    # backtrace() / gdb / perf / crash-dump stack walking in a release binary.
    set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -fno-asynchronous-unwind-tables")
    set(CMAKE_CXX_FLAGS "${CMAKE_CXX_FLAGS} -fno-asynchronous-unwind-tables")
endif()

#######################
# Target FS structure #
#######################

if(NOT TARGET_DIR_ROOT)
    if(NOT ANDROID)
        set(TARGET_DIR_ROOT "")
    else()
        set(TARGET_DIR_ROOT "/data/data/com.termux/files/usr")
    endif()
endif()

if(NOT TARGET_DIR_USR)
    if(NOT ANDROID)
        set(TARGET_DIR_USR "${TARGET_DIR_ROOT}/usr")
    else()
        set(TARGET_DIR_USR "${TARGET_DIR_ROOT}")
    endif()
endif()

if(NOT TARGET_DIR_HOME)
    if(iOS)
        set(TARGET_DIR_HOME "/var") # /var/mobile and /var/root, never under the /var/jb prefix of a rootless jailbreak
    elseif(APPLE)
        set(TARGET_DIR_HOME "${TARGET_DIR_ROOT}/Users")
    elseif(ANDROID)
        set(TARGET_DIR_HOME "/data/data/com.termux/files/home")
    else()
        set(TARGET_DIR_HOME "${TARGET_DIR_ROOT}/home")
    endif()
endif()

if(NOT TARGET_DIR_ETC)
    set(TARGET_DIR_ETC "${TARGET_DIR_ROOT}/etc")
endif()

message(STATUS "Target dirs: ROOT=\"${TARGET_DIR_ROOT}\" USR=\"${TARGET_DIR_USR}\" HOME=\"${TARGET_DIR_HOME}\" ETC=\"${TARGET_DIR_ETC}\"")

#https://cmake.org/cmake/help/latest/variable/CMAKE_INSTALL_PREFIX_INITIALIZED_TO_DEFAULT.html
if(CMAKE_INSTALL_PREFIX_INITIALIZED_TO_DEFAULT)
    set(CMAKE_INSTALL_PREFIX "${TARGET_DIR_USR}" CACHE PATH "..." FORCE)
endif()

if(NOT CMAKE_INSTALL_SYSCONFDIR)
    set(CMAKE_INSTALL_SYSCONFDIR "${TARGET_DIR_ETC}" CACHE PATH "..." FORCE)
endif()

#################
# Tweak version #
#################

if (SET_TWEAK AND EXISTS "${CMAKE_SOURCE_DIR}/.git")
    execute_process(
        COMMAND git describe --tags
        WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
        OUTPUT_VARIABLE PROJECT_VERSION_GIT
        OUTPUT_STRIP_TRAILING_WHITESPACE
    )
    string(REGEX MATCH "-[0-9]+" PROJECT_VERSION_TWEAK "${PROJECT_VERSION_GIT}")
endif()
if(PROJECT_VERSION_TWEAK)
    string(REGEX MATCH "[0-9]+" PROJECT_VERSION_TWEAK_NUM "${PROJECT_VERSION_TWEAK}")
else()
    set(PROJECT_VERSION_TWEAK_NUM 0)
endif()

#############
# Text data #
#############

function(fastfetch_encode_c_string STR OUTVAR)
    string(REGEX REPLACE "\n$" "" TEMP "${STR}")  # Remove trailing newline
    string(REPLACE "\\" "\\\\" TEMP "${TEMP}")    # Escape backslashes
    string(REPLACE "\n" "\\n" TEMP "${TEMP}")     # Replace newlines with \n
    string(REPLACE "\"" "\\\"" TEMP "${TEMP}")    # Replace quotes with \"
    set(${OUTVAR} "\"${TEMP}\"" PARENT_SCOPE)
endfunction(fastfetch_encode_c_string)

function(fastfetch_load_text FILENAME OUTVAR)
    file(READ "${FILENAME}" TEMP)
    fastfetch_encode_c_string("${TEMP}" TEMP)
    set(${OUTVAR} "${TEMP}" PARENT_SCOPE)
endfunction(fastfetch_load_text)

find_package(Python)
if(Python_FOUND)
    message(STATUS "Minifying 'help.json'")
    execute_process(COMMAND ${Python_EXECUTABLE} -c "import json,sys;json.dump(json.load(sys.stdin),sys.stdout,separators=(',',':'))"
                    INPUT_FILE "${CMAKE_CURRENT_SOURCE_DIR}/doc/help.json"
                    OUTPUT_VARIABLE DATATEXT_JSON_HELP)
    if(DATATEXT_JSON_HELP STREQUAL "")
        message(ERROR "DATATEXT_JSON_HELP is empty, which should not happen!")
    endif()
else()
    message(WARNING "Python3 is not found, 'help.json' will not be minified")
    file(READ "${CMAKE_CURRENT_SOURCE_DIR}/doc/help.json" DATATEXT_JSON_HELP)
endif()

if(ENABLE_EMBEDDED_PCIIDS AND NOT EXISTS "${PROJECT_BINARY_DIR}/fastfetch_pciids.c.inc")
    if(Python_FOUND)
        if(NOT EXISTS "${PROJECT_BINARY_DIR}/pci.ids")
            message(STATUS "'${PROJECT_BINARY_DIR}/pci.ids' is missing, downloading...")
            file(DOWNLOAD "https://pci-ids.ucw.cz/v2.2/pci.ids" "${PROJECT_BINARY_DIR}/pci.ids")
        endif()
        message(STATUS "Generating 'fastfetch_pciids.c.inc'")
        execute_process(COMMAND ${Python_EXECUTABLE} "${CMAKE_CURRENT_SOURCE_DIR}/scripts/gen-pciids.py" "${PROJECT_BINARY_DIR}/pci.ids"
                        OUTPUT_FILE "${PROJECT_BINARY_DIR}/fastfetch_pciids.c.inc"
                        RESULT_VARIABLE PYTHON_PCIIDS_RETCODE)
        if(NOT PYTHON_PCIIDS_RETCODE EQUAL 0)
            file(REMOVE "${PROJECT_BINARY_DIR}/fastfetch_pciids.c.inc")
            message(WARNING "Failed to generate 'fastfetch_pciids.c.inc'")
            set(ENABLE_EMBEDDED_PCIIDS OFF)
        endif()
    else()
        message(WARNING "Python3 is not found, 'fastfetch_pciids.c.inc' will not be generated")
        set(ENABLE_EMBEDDED_PCIIDS OFF)
    endif()
endif()

if(ENABLE_EMBEDDED_AMDGPUIDS AND NOT EXISTS "${PROJECT_BINARY_DIR}/fastfetch_amdgpuids.c.inc")
    if(Python_FOUND)
        if(NOT EXISTS "${PROJECT_BINARY_DIR}/amdgpu.ids")
            message(STATUS "'${PROJECT_BINARY_DIR}/amdgpu.ids' is missing, downloading...")
            file(DOWNLOAD "https://gitlab.freedesktop.org/mesa/drm/-/raw/main/data/amdgpu.ids" "${PROJECT_BINARY_DIR}/amdgpu.ids")
        endif()
        message(STATUS "Generating 'fastfetch_amdgpuids.c.inc'")
        execute_process(COMMAND ${Python_EXECUTABLE} "${CMAKE_CURRENT_SOURCE_DIR}/scripts/gen-amdgpuids.py" "${PROJECT_BINARY_DIR}/amdgpu.ids"
                        OUTPUT_FILE "${PROJECT_BINARY_DIR}/fastfetch_amdgpuids.c.inc"
                        RESULT_VARIABLE PYTHON_AMDGPUIDS_RETCODE)
        if(NOT PYTHON_AMDGPUIDS_RETCODE EQUAL 0)
            file(REMOVE "${PROJECT_BINARY_DIR}/fastfetch_amdgpuids.c.inc")
            message(WARNING "Failed to generate 'fastfetch_amdgpuids.c.inc'")
            set(ENABLE_EMBEDDED_AMDGPUIDS OFF)
        endif()
    else()
        message(WARNING "Python3 is not found, 'fastfetch_amdgpuids.c.inc' will not be generated")
        set(ENABLE_EMBEDDED_AMDGPUIDS OFF)
    endif()
endif()

if(Python_FOUND)
    message(STATUS "Generating 'fastfetch.1'")
    execute_process(COMMAND ${Python_EXECUTABLE} "${CMAKE_CURRENT_SOURCE_DIR}/scripts/gen-man.py"
                    OUTPUT_FILE "${PROJECT_BINARY_DIR}/fastfetch.1"
                    RESULT_VARIABLE PYTHON_MANPAGE_RETCODE)
        if(NOT PYTHON_MANPAGE_RETCODE EQUAL 0)
            message(FATAL_ERROR "Failed to generate 'fastfetch.1'")
        endif()
else()
    message(WARNING "Python3 is not found, use basic 'fastfetch.1.in' instead")
    string(TIMESTAMP FASTFETCH_BUILD_DATE "%d %B %Y" UTC)
    configure_file(doc/fastfetch.1.in fastfetch.1 @ONLY)
endif()

fastfetch_encode_c_string("${DATATEXT_JSON_HELP}" DATATEXT_JSON_HELP)

configure_file(src/fastfetch_config.h.in fastfetch_config.h @ONLY)
configure_file(src/fastfetch_datatext.h.in fastfetch_datatext.h @ONLY)
if(APPLE)
    # `mediaremoted` serves now-playing data only to clients whose bundle id starts
    # with "com.apple.": -[MRDMediaRemoteClient isAllowedAccessToDataFromPlayerPath:]
    # accepts the 0x200 entitlement bit either for the private
    # com.apple.mediaremote.now-playing-read-access entitlement or for that prefix,
    # and it derives the client's identity from the code signature / XPC audit token
    # rather than from the process's own NSBundle. Both the embedded
    # CFBundleIdentifier and the ad-hoc signing identifier below therefore have to
    # carry the prefix; keep them in sync through these variables.
    set(FASTFETCH_BUNDLE_ID "com.apple.fastfetch")
    set(FLASHFETCH_BUNDLE_ID "com.apple.flashfetch")
    # configure_file() inputs are not configure dependencies on their own, so
    # without this an edit to Info.plist.in never even regenerates Info.plist.
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/src/common/apple/Info.plist.in")
    # Each executable gets its own plist: the file is embedded with -sectcreate and read
    # back by the system as the bundle id, so two targets sharing one would leave one of
    # them advertising an identifier that its code signature does not match.
    set(BUNDLE_ID "${FASTFETCH_BUNDLE_ID}")
    configure_file(src/common/apple/Info.plist.in Info.plist @ONLY)
    if(BUILD_FLASHFETCH)
        set(BUNDLE_ID "${FLASHFETCH_BUNDLE_ID}")
        configure_file(src/common/apple/Info.plist.in Info.plist.flashfetch @ONLY)
    endif()
    unset(BUNDLE_ID)
    # ld derives the ad-hoc code-signing identifier from the output file name and
    # ignores the embedded CFBundleIdentifier, so the executables are re-signed with it.
    # A jailbroken iOS / tvOS device needs the re-signing anyway: it refuses to run the
    # linker-signed binary ld leaves behind (the process is SIGKILLed on exec). There is
    # no `codesign` outside macOS, so builds made on the device itself or cross-compiled
    # from Linux sign with `ldid`, which takes the identifier through `-I`.
    find_program(CODESIGN_EXECUTABLE codesign)
    if(iOS AND NOT CODESIGN_EXECUTABLE)
        find_program(LDID_EXECUTABLE ldid)
        if(NOT LDID_EXECUTABLE)
            message(FATAL_ERROR "Neither codesign nor ldid is found. One of them is required to ad-hoc sign iOS / tvOS executables.")
        endif()
    endif()
    function(fastfetch_apple_sign TARGET IDENTIFIER)
        if(LDID_EXECUTABLE)
            add_custom_command(TARGET ${TARGET} POST_BUILD
                COMMAND "${LDID_EXECUTABLE}" -S "-I${IDENTIFIER}" "$<TARGET_FILE:${TARGET}>"
                VERBATIM
            )
        else()
            add_custom_command(TARGET ${TARGET} POST_BUILD
                COMMAND "${CODESIGN_EXECUTABLE}" --force --sign - --identifier "${IDENTIFIER}" "$<TARGET_FILE:${TARGET}>"
                VERBATIM
            )
        endif()
    endfunction()
endif()

####################
# Ascii image data #
####################

file(GLOB LOGO_FILES CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/src/logo/ascii/[a-z_]/*.txt")
set(LOGO_BUILTIN_H "#pragma once\n#pragma GCC diagnostic ignored \"-Wtrigraphs\"\n\n")
foreach(file ${LOGO_FILES})
    fastfetch_load_text("${file}" content)
    get_filename_component(file "${file}" NAME_WE)
    string(TOUPPER "${file}" file)
    set(LOGO_BUILTIN_H "${LOGO_BUILTIN_H}#define FASTFETCH_DATATEXT_LOGO_${file} ${content}\n")
endforeach()
file(GENERATE OUTPUT logo_builtin.h CONTENT "${LOGO_BUILTIN_H}")

#######################
# libfastfetch target #
#######################

set(LIBFASTFETCH_SRC
    src/common/impl/commandoption.c
    src/common/impl/debug.c
    src/common/impl/duration.c
    src/common/impl/font.c
    src/common/impl/format.c
    src/common/impl/frequency.c
    src/common/impl/genconfig.c
    src/common/impl/init.c
    src/common/impl/jsonconfig.c
    src/common/impl/library.c
    src/common/impl/lua.c
    src/common/impl/netif.c
    src/common/impl/networking_common.c
    src/common/impl/option.c
    src/common/impl/parsing.c
    src/common/impl/percent.c
    src/common/impl/printing.c
    src/common/impl/properties.c
    src/common/impl/settings.c
    src/common/impl/size.c
    src/common/impl/temps.c
    src/common/impl/time.c
    src/common/impl/edidHelper.c
    src/common/impl/base64.c
    src/common/impl/FFcache.c
    src/common/impl/FFlist.c
    src/common/impl/FFstrbuf.c
    src/common/impl/path.c
    src/common/impl/FFPlatform.c
    src/common/impl/smbios.c
    src/common/impl/strutil.c
    src/common/impl/zlib.c
    src/detection/bluetoothradio/bluetoothradio.c
    src/detection/bootmgr/bootmgr.c
    src/detection/chassis/chassis.c
    src/detection/codec/codec.c
    src/detection/codec/codec_vulkan.c
    src/detection/cpu/cpu.c
    src/detection/cpu/cpu_x86.c
    src/detection/cpuusage/cpuusage.c
    src/detection/command/command.c
    src/detection/disk/disk.c
    src/detection/diskio/diskio.c
    src/detection/displayserver/displayserver.c
    src/detection/editor/editor.c
    src/detection/font/font.c
    src/detection/gpu/gpu.c
    src/detection/host/host_mac.c
    src/detection/input/input.c
    src/detection/media/media.c
    src/detection/netio/netio.c
    src/detection/opencl/opencl.c
    src/detection/opengl/opengl_shared.c
    src/detection/os/os.c
    src/detection/packages/packages.c
    src/detection/physicalmemory/physicalmemory.c
    src/detection/publicip/publicip.c
    src/detection/terminaltheme/terminaltheme.c
    src/detection/top/top.c
    src/detection/terminalfont/terminalfont.c
    src/detection/terminalshell/terminalshell.c
    src/detection/version/version.c
    src/detection/vulkan/vulkan.c
    src/detection/weather/weather.c
    src/detection/zpool/zpool.c
    src/logo/builtin.c
    src/logo/logo.c
    src/logo/spin/render.c
    src/logo/spin/spin.c
    src/modules/modules.c
    src/options/display.c
    src/options/logo.c
    src/options/general.c
)

if(ENABLE_IMAGE_LOGO)
    list(APPEND LIBFASTFETCH_SRC
        src/logo/image/image.c
        src/logo/image/im6.c
        src/logo/image/im7.c
        src/logo/image/sixel.c
    )
    if(ANDROID)
        list(APPEND LIBFASTFETCH_SRC
            src/logo/image/aid.c
        )
    endif()
endif()

foreach(FF_MODULE_DIR ${FF_MODULE_DIRS})
    list(APPEND LIBFASTFETCH_SRC
        src/modules/${FF_MODULE_DIR}/${FF_MODULE_DIR}.c
    )
endforeach()

if(LINUX)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/dbus.c
        src/common/impl/io_unix.c
        src/common/impl/netif_linux.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/kmod_linux.c
        src/common/linux/macsmc.c
        src/detection/battery/battery_linux.c
        src/detection/bios/bios_linux.c
        src/detection/board/board_linux.c
        src/detection/bootmgr/bootmgr_linux.c
        src/detection/brightness/brightness_linux.c
        src/detection/btrfs/btrfs_linux.c
        src/detection/chassis/chassis_linux.c
        src/detection/codec/codec_linux.c
        src/detection/cpu/cpu_linux.c
        src/detection/cpucache/cpucache_linux.c
        src/detection/cpuusage/cpuusage_linux.c
        src/detection/cursor/cursor_linux.c
        src/detection/bluetooth/bluetooth_linux.c
        src/detection/bluetoothradio/bluetoothradio_linux.c
        src/detection/disk/disk_linux.c
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_linux.c
        src/detection/physicalmemory/physicalmemory_linux.c
        src/detection/physicalmemory/physicalmemory_shared.c
        src/detection/diskio/diskio_linux.c
        src/detection/displayserver/linux/displayserver_linux.c
        src/detection/displayserver/linux/common.c
        src/detection/displayserver/linux/drm.c
        src/detection/displayserver/linux/wayland/wayland.c
        src/detection/displayserver/linux/wayland/mutter.c
        src/detection/displayserver/linux/wayland/global-output.c
        src/detection/displayserver/linux/wayland/wl-output-protocol.c
        src/detection/displayserver/linux/wayland/wp-color-management-v1-protocol.c
        src/detection/displayserver/linux/wayland/kde-output.c
        src/detection/displayserver/linux/wayland/kde-output-device-v2-protocol.c
        src/detection/displayserver/linux/wayland/xdg-output-unstable-v1-protocol.c
        src/detection/displayserver/linux/wmde.c
        src/detection/displayserver/linux/xcb.c
        src/detection/displayserver/linux/xlib.c
        src/detection/font/font_linux.c
        src/detection/gpu/gpu_linux.c
        src/detection/gpu/gpu_drm.c
        src/detection/gpu/gpu_pci.c
        src/detection/gpu/gpu_windows.c
        src/detection/gtk_qt/gtk.c
        src/detection/host/host_linux.c
        src/detection/icons/icons_linux.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_linux.c
        src/detection/libc/libc_linux.c
        src/detection/lm/lm_linux.c
        src/detection/loadavg/loadavg_linux.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/gamepad/gamepad_linux.c
        src/detection/media/media_linux.c
        src/detection/memory/memory_linux.c
        src/detection/netio/netio_linux.c
        src/detection/opengl/opengl_linux.c
        src/detection/os/os_linux.c
        src/detection/packages/packages_linux.c
        src/detection/packages/packages_nix.c
        src/detection/poweradapter/poweradapter_linux.c
        src/detection/powerprofile/powerprofile_linux.c
        src/detection/processes/processes_linux.c
        src/detection/gtk_qt/qt.c
        src/detection/sound/sound_linux.c
        src/detection/swap/swap_linux.c
        src/detection/terminalfont/terminalfont_linux.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_linux.c
        src/detection/top/top_linux.c
        src/detection/tpm/tpm_linux.c
        src/detection/npu/npu_linux.c
        src/detection/uptime/uptime_linux.c
        src/detection/users/users_linux.c
        src/detection/wallpaper/wallpaper_linux.c
        src/detection/wifi/wifi_linux.c
        src/detection/wm/wm_linux.c
        src/detection/de/de_linux.c
        src/detection/wmtheme/wmtheme_linux.c
        src/detection/camera/camera_linux.c
    )
elseif(ANDROID)
    list(APPEND LIBFASTFETCH_SRC
        src/common/android/applabel.c
        src/common/android/binder.c
        src/common/android/dex.c
        src/common/android/package.c
        src/common/android/zip.c
        src/common/impl/dbus.c
        src/common/impl/io_unix.c
        src/common/impl/netif_linux.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/kmod_linux.c
        src/detection/battery/battery_android.c
        src/detection/bios/bios_android.c
        src/detection/bluetooth/bluetooth_nosupport.c
        src/detection/bluetoothradio/bluetoothradio_nosupport.c
        src/detection/board/board_android.c
        src/detection/bootmgr/bootmgr_nosupport.c
        src/detection/brightness/brightness_nosupport.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_nosupport.c
        src/detection/codec/codec_android.c
        src/detection/cpu/cpu_linux.c
        src/detection/cpucache/cpucache_linux.c
        src/detection/cursor/cursor_linux.c
        src/detection/cpuusage/cpuusage_linux.c
        src/detection/disk/disk_linux.c
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_linux.c
        src/detection/physicalmemory/physicalmemory_nosupport.c
        src/detection/diskio/diskio_linux.c
        src/detection/displayserver/displayserver_android.c
        src/detection/displayserver/linux/wayland/wayland.c
        src/detection/displayserver/linux/wayland/mutter.c
        src/detection/displayserver/linux/wayland/global-output.c
        src/detection/displayserver/linux/wayland/kde-output.c
        src/detection/displayserver/linux/wayland/wl-output-protocol.c
        src/detection/displayserver/linux/wayland/wp-color-management-v1-protocol.c
        src/detection/displayserver/linux/wayland/kde-output-device-v2-protocol.c
        src/detection/displayserver/linux/wayland/xdg-output-unstable-v1-protocol.c
        src/detection/displayserver/linux/common.c
        src/detection/displayserver/linux/wmde.c
        src/detection/displayserver/linux/xcb.c
        src/detection/displayserver/linux/xlib.c
        src/detection/gtk_qt/gtk.c
        src/detection/gtk_qt/qt.c
        src/detection/font/font_linux.c
        src/detection/gpu/gpu_android.c
        src/detection/host/host_android.c
        src/detection/icons/icons_linux.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_nosupport.c
        src/detection/libc/libc_android.c
        src/detection/lm/lm_nosupport.c
        src/detection/loadavg/loadavg_linux.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/gamepad/gamepad_nosupport.c
        src/detection/media/media_android.c
        src/detection/media/media_linux.c
        src/detection/memory/memory_linux.c
        src/detection/netio/netio_linux.c
        src/detection/opengl/opengl_linux.c
        src/detection/os/os_android.c
        src/detection/packages/packages_linux.c
        src/detection/packages/packages_nix.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_android.c
        src/detection/processes/processes_linux.c
        src/detection/sound/sound_android.c
        src/detection/sound/sound_linux.c
        src/detection/swap/swap_linux.c
        src/detection/terminalfont/terminalfont_android.c
        src/detection/terminalfont/terminalfont_linux.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_linux.c
        src/detection/top/top_linux.c
        src/detection/tpm/tpm_nosupport.c
        src/detection/npu/npu_nosupport.c
        src/detection/uptime/uptime_linux.c
        src/detection/users/users_linux.c
        src/detection/wallpaper/wallpaper_android.c
        src/detection/wallpaper/wallpaper_linux.c
        src/detection/wifi/wifi_android.c
        src/detection/wm/wm_linux.c
        src/detection/de/de_linux.c
        src/detection/wmtheme/wmtheme_linux.c
        src/detection/camera/camera_android.c
    )
elseif(OHOS)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/io_unix.c
        src/common/impl/netif_linux.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/kmod_nosupport.c
        src/detection/battery/battery_ohos.c
        src/detection/bios/bios_ohos.c
        src/detection/board/board_ohos.c
        src/detection/bootmgr/bootmgr_nosupport.c
        src/detection/brightness/brightness_nosupport.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_nosupport.c
        src/detection/codec/codec_nosupport.c
        src/detection/cpu/cpu_linux.c
        src/detection/cpucache/cpucache_linux.c
        src/detection/cpuusage/cpuusage_linux.c
        src/detection/cursor/cursor_ohos.c
        src/detection/bluetooth/bluetooth_nosupport.c
        src/detection/bluetoothradio/bluetoothradio_nosupport.c
        src/detection/disk/disk_linux.c
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_linux.c
        src/detection/physicalmemory/physicalmemory_nosupport.c
        src/detection/diskio/diskio_linux.c
        src/detection/displayserver/displayserver_ohos.c
        src/detection/font/font_nosupport.c
        src/detection/gpu/gpu_android.c
        src/detection/host/host_ohos.c
        src/detection/icons/icons_nosupport.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_ohos.c
        src/detection/libc/libc_linux.c
        src/detection/lm/lm_nosupport.c
        src/detection/loadavg/loadavg_linux.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/gamepad/gamepad_ohos.c
        src/detection/media/media_nosupport.c
        src/detection/memory/memory_linux.c
        src/detection/netio/netio_linux.c
        src/detection/opengl/opengl_linux.c
        src/detection/os/os_ohos.c
        src/detection/packages/packages_ohos.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_nosupport.c
        src/detection/processes/processes_linux.c
        src/detection/sound/sound_ohos.c
        src/detection/swap/swap_linux.c
        src/detection/terminalfont/terminalfont_nosupport.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_nosupport.c
        src/detection/top/top_linux.c
        src/detection/tpm/tpm_nosupport.c
        src/detection/npu/npu_nosupport.c
        src/detection/uptime/uptime_linux.c
        src/detection/users/users_linux.c
        src/detection/wallpaper/wallpaper_nosupport.c
        src/detection/wifi/wifi_ohos.c
        src/detection/wm/wm_nosupport.c
        src/detection/de/de_nosupport.c
        src/detection/wmtheme/wmtheme_nosupport.c
        src/detection/camera/camera_ohos.c
    )
elseif(FreeBSD)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/dbus.c
        src/common/impl/io_unix.c
        src/common/impl/netif_bsd.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/sysctl.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/kmod_bsd.c
        src/detection/battery/battery_bsd.c
        src/detection/bios/bios_bsd.c
        src/detection/bluetoothradio/bluetoothradio_nosupport.c
        src/detection/board/board_bsd.c
        src/detection/bootmgr/bootmgr_bsd.c
        src/detection/brightness/brightness_bsd.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_bsd.c
        src/detection/codec/codec_linux.c
        src/detection/cpu/cpu_bsd.c
        src/detection/cpucache/cpucache_shared.c
        src/detection/cpuusage/cpuusage_bsd.c
        src/detection/cursor/cursor_linux.c
        src/detection/disk/disk_bsd.c
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_bsd.c
        src/detection/physicalmemory/physicalmemory_shared.c
        src/detection/diskio/diskio_bsd.c
        src/detection/displayserver/linux/displayserver_linux.c
        src/detection/displayserver/linux/common.c
        src/detection/displayserver/linux/drm.c
        src/detection/displayserver/linux/wayland/wayland.c
        src/detection/displayserver/linux/wayland/mutter.c
        src/detection/displayserver/linux/wayland/global-output.c
        src/detection/displayserver/linux/wayland/kde-output.c
        src/detection/displayserver/linux/wayland/wl-output-protocol.c
        src/detection/displayserver/linux/wayland/wp-color-management-v1-protocol.c
        src/detection/displayserver/linux/wayland/kde-output-device-v2-protocol.c
        src/detection/displayserver/linux/wayland/xdg-output-unstable-v1-protocol.c
        src/detection/displayserver/linux/wmde.c
        src/detection/displayserver/linux/xcb.c
        src/detection/displayserver/linux/xlib.c
        src/detection/font/font_linux.c
        src/detection/gpu/gpu_bsd.c
        src/detection/gpu/gpu_drm.c
        src/detection/gpu/gpu_pci.c
        src/detection/gpu/gpu_bsddrm.c
        src/detection/gtk_qt/gtk.c
        src/detection/host/host_bsd.c
        src/detection/lm/lm_linux.c
        src/detection/icons/icons_linux.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_bsd.c
        src/detection/libc/libc_bsd.c
        src/detection/loadavg/loadavg_bsd.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/gamepad/gamepad_bsd.c
        src/detection/media/media_linux.c
        src/detection/memory/memory_bsd.c
        src/detection/netio/netio_bsd.c
        src/detection/opengl/opengl_linux.c
        src/detection/os/os_bsd.c
        src/detection/packages/packages_bsd.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_nosupport.c
        src/detection/gtk_qt/qt.c
        src/detection/sound/sound_bsd.c
        src/detection/swap/swap_bsd.c
        src/detection/terminalfont/terminalfont_linux.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_linux.c
        src/detection/tpm/tpm_bsd.c
        src/detection/npu/npu_nosupport.c
        src/detection/uptime/uptime_bsd.c
        src/detection/users/users_linux.c
        src/detection/wallpaper/wallpaper_linux.c
        src/detection/wm/wm_linux.c
        src/detection/de/de_linux.c
        src/detection/wmtheme/wmtheme_linux.c
        src/detection/camera/camera_linux.c
    )
    if(DragonFly)
        list(APPEND LIBFASTFETCH_SRC
            src/detection/bluetooth/bluetooth_nosupport.c
            src/detection/processes/processes_dbsd.c
            src/detection/top/top_dbsd.c
            src/detection/wifi/wifi_nosupport.c
        )
    else()
        list(APPEND LIBFASTFETCH_SRC
            src/detection/bluetooth/bluetooth_bsd.c
            src/detection/processes/processes_bsd.c
            src/detection/top/top_bsd.c
            src/detection/wifi/wifi_bsd.c
        )
    endif()
elseif(NetBSD)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/dbus.c
        src/common/impl/io_unix.c
        src/common/impl/netif_bsd.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/sysctl.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/kmod_nbsd.c
        src/detection/battery/battery_nbsd.c
        src/detection/bios/bios_nbsd.c
        src/detection/bluetooth/bluetooth_bsd.c
        src/detection/bluetoothradio/bluetoothradio_nosupport.c
        src/detection/board/board_nbsd.c
        src/detection/bootmgr/bootmgr_bsd.c
        src/detection/brightness/brightness_nbsd.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_nbsd.c
        src/detection/codec/codec_linux.c
        src/detection/cpu/cpu_nbsd.c
        src/detection/cpucache/cpucache_shared.c
        src/detection/cpuusage/cpuusage_bsd.c
        src/detection/cursor/cursor_linux.c
        src/detection/disk/disk_bsd.c
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_nbsd.c
        src/detection/physicalmemory/physicalmemory_shared.c
        src/detection/diskio/diskio_nbsd.c
        src/detection/displayserver/linux/displayserver_linux.c
        src/detection/displayserver/linux/common.c
        src/detection/displayserver/linux/drm.c
        src/detection/displayserver/linux/wayland/wayland.c
        src/detection/displayserver/linux/wayland/mutter.c
        src/detection/displayserver/linux/wayland/global-output.c
        src/detection/displayserver/linux/wayland/kde-output.c
        src/detection/displayserver/linux/wayland/wl-output-protocol.c
        src/detection/displayserver/linux/wayland/wp-color-management-v1-protocol.c
        src/detection/displayserver/linux/wayland/kde-output-device-v2-protocol.c
        src/detection/displayserver/linux/wayland/xdg-output-unstable-v1-protocol.c
        src/detection/displayserver/linux/wmde.c
        src/detection/displayserver/linux/xcb.c
        src/detection/displayserver/linux/xlib.c
        src/detection/font/font_linux.c
        src/detection/gpu/gpu_nbsd.c
        src/detection/gpu/gpu_pci.c
        src/detection/gtk_qt/gtk.c
        src/detection/host/host_nbsd.c
        src/detection/lm/lm_linux.c
        src/detection/icons/icons_linux.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_nosupport.c
        src/detection/libc/libc_nosupport.c
        src/detection/loadavg/loadavg_bsd.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/gamepad/gamepad_nosupport.c
        src/detection/media/media_linux.c
        src/detection/memory/memory_nbsd.c
        src/detection/netio/netio_bsd.c
        src/detection/opengl/opengl_linux.c
        src/detection/os/os_nbsd.c
        src/detection/packages/packages_nbsd.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_nosupport.c
        src/detection/processes/processes_nbsd.c
        src/detection/gtk_qt/qt.c
        src/detection/sound/sound_nbsd.c
        src/detection/swap/swap_obsd.c
        src/detection/terminalfont/terminalfont_linux.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_linux.c
        src/detection/tpm/tpm_nosupport.c
        src/detection/npu/npu_nosupport.c
        src/detection/top/top_nbsd.c
        src/detection/uptime/uptime_bsd.c
        src/detection/users/users_linux.c
        src/detection/wallpaper/wallpaper_linux.c
        src/detection/wifi/wifi_nbsd.c
        src/detection/wm/wm_linux.c
        src/detection/de/de_linux.c
        src/detection/wmtheme/wmtheme_linux.c
        src/detection/camera/camera_linux.c
    )
elseif(OpenBSD)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/dbus.c
        src/common/impl/io_unix.c
        src/common/impl/netif_bsd.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/sysctl.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/smbios.c
        src/common/impl/kmod_nosupport.c
        src/detection/battery/battery_obsd.c
        src/detection/bios/bios_windows.c
        src/detection/bluetooth/bluetooth_nosupport.c
        src/detection/bluetoothradio/bluetoothradio_nosupport.c
        src/detection/board/board_windows.c
        src/detection/bootmgr/bootmgr_bsd.c
        src/detection/brightness/brightness_obsd.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_windows.c
        src/detection/codec/codec_linux.c
        src/detection/cpu/cpu_obsd.c
        src/detection/cpucache/cpucache_shared.c
        src/detection/cpuusage/cpuusage_bsd.c
        src/detection/cursor/cursor_linux.c
        src/detection/disk/disk_bsd.c
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_obsd.c
        src/detection/physicalmemory/physicalmemory_shared.c
        src/detection/diskio/diskio_obsd.c
        src/detection/displayserver/linux/displayserver_linux.c
        src/detection/displayserver/linux/common.c
        src/detection/displayserver/linux/drm.c
        src/detection/displayserver/linux/wayland/wayland.c
        src/detection/displayserver/linux/wayland/mutter.c
        src/detection/displayserver/linux/wayland/global-output.c
        src/detection/displayserver/linux/wayland/kde-output.c
        src/detection/displayserver/linux/wayland/wl-output-protocol.c
        src/detection/displayserver/linux/wayland/wp-color-management-v1-protocol.c
        src/detection/displayserver/linux/wayland/kde-output-device-v2-protocol.c
        src/detection/displayserver/linux/wayland/xdg-output-unstable-v1-protocol.c
        src/detection/displayserver/linux/wmde.c
        src/detection/displayserver/linux/xcb.c
        src/detection/displayserver/linux/xlib.c
        src/detection/font/font_linux.c
        src/detection/gpu/gpu_pci.c
        src/detection/gpu/gpu_obsd.c
        src/detection/gpu/gpu_drm.c
        src/detection/gpu/gpu_bsddrm.c
        src/detection/gtk_qt/gtk.c
        src/detection/host/host_obsd.c
        src/detection/lm/lm_linux.c
        src/detection/icons/icons_linux.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_nosupport.c
        src/detection/libc/libc_nosupport.c
        src/detection/loadavg/loadavg_bsd.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/gamepad/gamepad_nosupport.c
        src/detection/media/media_linux.c
        src/detection/memory/memory_obsd.c
        src/detection/netio/netio_bsd.c
        src/detection/opengl/opengl_linux.c
        src/detection/os/os_obsd.c
        src/detection/packages/packages_obsd.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_obsd.c
        src/detection/processes/processes_obsd.c
        src/detection/gtk_qt/qt.c
        src/detection/sound/sound_obsd.c
        src/detection/swap/swap_obsd.c
        src/detection/terminalfont/terminalfont_linux.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_linux.c
        src/detection/tpm/tpm_nosupport.c
        src/detection/npu/npu_nosupport.c
        src/detection/top/top_obsd.c
        src/detection/uptime/uptime_bsd.c
        src/detection/users/users_obsd.c
        src/detection/wallpaper/wallpaper_linux.c
        src/detection/wifi/wifi_obsd.c
        src/detection/wm/wm_linux.c
        src/detection/de/de_linux.c
        src/detection/wmtheme/wmtheme_linux.c
        src/detection/camera/camera_linux.c
    )
elseif(iOS)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/io_unix.c
        src/common/impl/netif_bsd.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/sysctl.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_apple.c
        src/common/impl/kmod_nosupport.c
        src/common/apple/cf_helpers.c
        src/common/apple/version.m
        src/detection/bluetooth/bluetooth_nosupport.c
        src/detection/bluetoothradio/bluetoothradio_nosupport.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_apple.c
        src/detection/codec/codec_apple.c
        src/detection/cpu/cpu_apple.c
        src/detection/cpucache/cpucache_apple.c
        src/detection/cpuusage/cpuusage_apple.c
        src/detection/cursor/cursor_nosupport.c
        src/detection/disk/disk_bsd.c
        src/detection/displayserver/displayserver_ios.c
        src/detection/gpu/gpu_ios.c
        src/detection/host/host_ios.c
        src/detection/icons/icons_nosupport.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/lm/lm_nosupport.c
        src/detection/loadavg/loadavg_bsd.c
        src/detection/libc/libc_apple.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/media/media_apple.m
        src/detection/memory/memory_apple.c
        src/detection/opengl/opengl_nosupport.c
        src/detection/os/os_ios.m
        src/detection/packages/packages_ios.c
        src/detection/powerprofile/powerprofile_ios.m
        src/detection/processes/processes_apple.c
        src/detection/swap/swap_apple.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/top/top_apple.c
        src/detection/uptime/uptime_bsd.c
        src/detection/users/users_linux.c
        src/detection/wifi/wifi_nosupport.c
        src/detection/de/de_nosupport.c
    )
    if(tvOS)
        # The tvOS SDK ships no IOKit at all, so the IORegistry based detectors stay stubs.
        # An Apple TV has no battery to report anyway.
        list(APPEND LIBFASTFETCH_SRC
            src/detection/battery/battery_nosupport.c
            src/detection/bios/bios_nosupport.c
            src/detection/board/board_nosupport.c
            src/detection/bootmgr/bootmgr_nosupport.c
            src/detection/brightness/brightness_nosupport.c
            src/detection/camera/camera_nosupport.c
            src/detection/diskio/diskio_nosupport.c
            src/detection/dns/dns_nosupport.c
            src/detection/font/font_nosupport.c
            src/detection/gamepad/gamepad_nosupport.c
            src/detection/input/input_nosupport.c
            src/detection/netio/netio_nosupport.c
            src/detection/npu/npu_nosupport.c
            src/detection/physicalmemory/physicalmemory_nosupport.c
            src/detection/physicaldisk/physicaldisk_nosupport.c
            src/detection/poweradapter/poweradapter_nosupport.c
            src/detection/sound/sound_nosupport.c
            src/detection/terminalfont/terminalfont_nosupport.c
            src/detection/theme/theme_nosupport.c
            src/detection/wallpaper/wallpaper_nosupport.c
            src/detection/wm/wm_nosupport.c
            src/detection/wmtheme/wmtheme_nosupport.c
            src/detection/tpm/tpm_nosupport.c
        )
    else()
        list(APPEND LIBFASTFETCH_SRC
            src/detection/battery/battery_ios.c
            src/detection/bios/bios_apple.c
            src/detection/board/board_apple.c
            src/detection/bootmgr/bootmgr_apple.c
            src/detection/brightness/brightness_ios.m
            src/detection/camera/camera_apple.m
            src/detection/diskio/diskio_apple.c
            src/detection/dns/dns_ios.c
            src/detection/font/font_ios.m
            src/detection/gamepad/gamepad_ios.m
            src/detection/input/input_apple.c
            src/detection/netio/netio_ios.c
            src/detection/npu/npu_apple.c
            src/detection/physicalmemory/physicalmemory_apple.m
            src/detection/physicaldisk/physicaldisk_apple.c
            src/detection/poweradapter/poweradapter_apple.c
            src/detection/sound/sound_ios.m
            src/detection/theme/theme_ios.c
            src/detection/terminalfont/terminalfont_ios.m
            src/detection/wallpaper/wallpaper_ios.m
            src/detection/wm/wm_ios.c
            src/detection/wmtheme/wmtheme_ios.m
            src/detection/tpm/tpm_apple.c
        )
    endif()
    if(ENABLE_IMAGE_LOGO)
        list(APPEND LIBFASTFETCH_SRC
            src/logo/image/imageio.c
        )
    endif()
elseif(APPLE)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/io_unix.c
        src/common/impl/netif_bsd.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/sysctl.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_apple.c
        src/common/impl/kmod_apple.c
        src/common/apple/cf_helpers.c
        src/common/apple/osascript.m
        src/common/apple/smc_temps.c
        src/common/apple/version.m
        src/detection/battery/battery_apple.c
        src/detection/bluetooth/bluetooth_apple.m
        src/detection/bluetoothradio/bluetoothradio_apple.m
        src/detection/bootmgr/bootmgr_apple.c
        src/detection/brightness/brightness_apple.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/codec/codec_apple.c
        src/detection/cpu/cpu_apple.c
        src/detection/cpucache/cpucache_apple.c
        src/detection/cpuusage/cpuusage_apple.c
        src/detection/cursor/cursor_apple.c
        src/detection/disk/disk_bsd.c
        src/detection/dns/dns_apple.c
        src/detection/physicaldisk/physicaldisk_apple.c
        src/detection/diskio/diskio_apple.c
        src/detection/displayserver/displayserver_apple.c
        src/detection/font/font_apple.m
        src/detection/gpu/gpu_apple.c
        src/detection/gpu/gpu_apple.m
        src/detection/icons/icons_nosupport.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_apple.c
        src/detection/lm/lm_apple.m
        src/detection/loadavg/loadavg_bsd.c
        src/detection/libc/libc_apple.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/localip/localip_apple.c
        src/detection/gamepad/gamepad_apple.m
        src/detection/media/media_apple.m
        src/detection/memory/memory_apple.c
        src/detection/netio/netio_apple.c
        src/detection/opengl/opengl_apple.c
        src/detection/os/os_apple.m
        src/detection/packages/packages_apple.c
        src/detection/packages/packages_nix.c
        src/detection/poweradapter/poweradapter_apple.c
        src/detection/powerprofile/powerprofile_apple.m
        src/detection/processes/processes_apple.c
        src/detection/sound/sound_apple.c
        src/detection/swap/swap_apple.c
        src/detection/terminalfont/terminalfont_apple.m
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_apple.c
        src/detection/top/top_apple.c
        src/detection/tpm/tpm_apple.c
        src/detection/npu/npu_apple.c
        src/detection/uptime/uptime_bsd.c
        src/detection/users/users_linux.c
        src/detection/wallpaper/wallpaper_apple.m
        src/detection/wifi/wifi_apple.m
        src/detection/wm/wm_apple.m
        src/detection/de/de_nosupport.c
        src/detection/wmtheme/wmtheme_apple.c
        src/detection/camera/camera_apple.m
    )
    if(ENABLE_IMAGE_LOGO)
        list(APPEND LIBFASTFETCH_SRC
            src/logo/image/imageio.c
        )
    endif()
    # CMAKE_SYSTEM_PROCESSOR has been normalized before
    if(CMAKE_SYSTEM_PROCESSOR STREQUAL "amd64")
        list(APPEND LIBFASTFETCH_SRC
            src/detection/bios/bios_windows.c
            src/detection/board/board_windows.c
            src/detection/chassis/chassis_windows.c
            src/detection/host/host_windows.c
            src/detection/physicalmemory/physicalmemory_shared.c
        )
    else()
        list(APPEND LIBFASTFETCH_SRC
            src/detection/bios/bios_apple.c
            src/detection/board/board_apple.c
            src/detection/chassis/chassis_apple.c
            src/detection/host/host_apple.c
            src/detection/physicalmemory/physicalmemory_apple.m
        )
    endif()
elseif(WIN32)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/io_windows.c
        src/common/impl/netif_windows.c
        src/common/impl/networking_windows.c
        src/common/impl/processing_windows.c
        src/common/impl/FFPlatform_windows.c
        src/common/impl/binary_windows.c
        src/common/impl/kmod_windows.c
        src/common/windows/getline.c
        src/common/windows/com.c
        src/common/windows/folders.c
        src/common/windows/glob.c
        src/common/windows/registry.c
        src/common/windows/unicode.c
        src/common/windows/variant.cpp
        src/common/windows/winrt.cpp
        src/common/windows/version.c
        src/detection/battery/battery_windows.c
        src/detection/bios/bios_windows.c
        src/detection/bluetooth/bluetooth_windows.c
        src/detection/bluetooth/bluetooth_windows.cpp
        src/detection/bluetoothradio/bluetoothradio_windows.c
        src/detection/board/board_windows.c
        src/detection/bootmgr/bootmgr_windows.c
        src/detection/brightness/brightness_windows.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_windows.c
        src/detection/codec/codec_windows.cpp
        src/detection/cpu/cpu_windows.c
        src/detection/cpucache/cpucache_windows.c
        src/detection/cpuusage/cpuusage_windows.c
        src/detection/cursor/cursor_windows.c
        src/detection/disk/disk_windows.c
        src/detection/physicaldisk/physicaldisk_windows.c
        src/detection/diskio/diskio_windows.c
        src/detection/displayserver/displayserver_windows.c
        src/detection/dns/dns_windows.c
        src/detection/font/font_windows.c
        src/detection/gpu/gpu_windows.c
        src/detection/gpu/gpu_windows.cpp
        src/detection/host/host_windows.c
        src/detection/icons/icons_windows.c
        src/detection/initsystem/initsystem_windows.c
        src/detection/input/input_windows.c
        src/detection/libc/libc_windows.cpp
        src/detection/lm/lm_windows.c
        src/detection/loadavg/loadavg_nosupport.c
        src/detection/locale/locale_windows.c
        src/detection/localip/localip_windows.c
        src/detection/gamepad/gamepad_windows.c
        src/detection/media/media_windows.cpp
        src/detection/memory/memory_windows.c
        src/detection/physicalmemory/physicalmemory_shared.c
        src/detection/netio/netio_windows.c
        src/detection/opengl/opengl_windows.c
        src/detection/os/os_windows.c
        src/detection/packages/packages_windows.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_windows.c
        src/detection/processes/processes_windows.c
        src/detection/sound/sound_windows.cpp
        src/detection/swap/swap_windows.c
        src/detection/terminalfont/terminalfont_windows.c
        src/detection/terminalshell/terminalshell_windows.c
        src/detection/terminalsize/terminalsize_windows.c
        src/detection/theme/theme_windows.c
        src/detection/top/top_windows.c
        src/detection/tpm/tpm_windows.c
        src/detection/npu/npu_windows.c
        src/detection/uptime/uptime_windows.c
        src/detection/users/users_windows.c
        src/detection/wallpaper/wallpaper_windows.cpp
        src/detection/wifi/wifi_windows.c
        src/detection/wm/wm_windows.c
        src/detection/de/de_nosupport.c
        src/detection/wmtheme/wmtheme_windows.c
        src/detection/camera/camera_windows.cpp
    )
    if(ENABLE_IMAGE_LOGO)
        list(APPEND LIBFASTFETCH_SRC
            src/logo/image/wic.cpp
        )
    endif()
elseif(SunOS)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/dbus.c
        src/common/impl/io_unix.c
        src/common/impl/netif_bsd.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/kmod_sunos.c
        src/detection/battery/battery_sunos.c
        src/detection/bios/bios_windows.c
        src/detection/board/board_windows.c
        src/detection/bootmgr/bootmgr_nosupport.c
        src/detection/brightness/brightness_nosupport.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_windows.c
        src/detection/cpu/cpu_sunos.c
        src/detection/cpucache/cpucache_shared.c
        src/detection/cpuusage/cpuusage_sunos.c
        src/detection/cursor/cursor_linux.c
        src/detection/bluetooth/bluetooth_nosupport.c
        src/detection/bluetoothradio/bluetoothradio_nosupport.c
        src/detection/codec/codec_linux.c
        src/detection/disk/disk_sunos.c
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_sunos.c
        src/detection/physicalmemory/physicalmemory_shared.c
        src/detection/diskio/diskio_sunos.c
        src/detection/displayserver/linux/displayserver_linux.c
        src/detection/displayserver/linux/common.c
        src/detection/displayserver/linux/drm.c
        src/detection/displayserver/linux/wayland/wayland.c
        src/detection/displayserver/linux/wayland/mutter.c
        src/detection/displayserver/linux/wayland/global-output.c
        src/detection/displayserver/linux/wayland/kde-output.c
        src/detection/displayserver/linux/wayland/wl-output-protocol.c
        src/detection/displayserver/linux/wayland/wp-color-management-v1-protocol.c
        src/detection/displayserver/linux/wayland/kde-output-device-v2-protocol.c
        src/detection/displayserver/linux/wayland/xdg-output-unstable-v1-protocol.c
        src/detection/displayserver/linux/wmde.c
        src/detection/displayserver/linux/xcb.c
        src/detection/displayserver/linux/xlib.c
        src/detection/font/font_linux.c
        src/detection/gpu/gpu_sunos.c
        src/detection/gpu/gpu_pci.c
        src/detection/gtk_qt/gtk.c
        src/detection/host/host_windows.c
        src/detection/icons/icons_linux.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_nosupport.c
        src/detection/libc/libc_nosupport.c
        src/detection/lm/lm_linux.c
        src/detection/loadavg/loadavg_sunos.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/gamepad/gamepad_nosupport.c
        src/detection/media/media_linux.c
        src/detection/memory/memory_sunos.c
        src/detection/netio/netio_sunos.c
        src/detection/opengl/opengl_linux.c
        src/detection/os/os_sunos.c
        src/detection/packages/packages_sunos.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_nosupport.c
        src/detection/processes/processes_sunos.c
        src/detection/gtk_qt/qt.c
        src/detection/sound/sound_sunos.c
        src/detection/swap/swap_sunos.c
        src/detection/terminalfont/terminalfont_linux.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_linux.c
        src/detection/top/top_sunos.c
        src/detection/tpm/tpm_nosupport.c
        src/detection/npu/npu_nosupport.c
        src/detection/uptime/uptime_sunos.c
        src/detection/users/users_linux.c
        src/detection/wallpaper/wallpaper_linux.c
        src/detection/wifi/wifi_sunos.c
        src/detection/wm/wm_nosupport.c
        src/detection/de/de_linux.c
        src/detection/wmtheme/wmtheme_linux.c
        src/detection/camera/camera_nosupport.c
    )
elseif(Haiku)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/dbus.c
        src/common/impl/io_unix.c
        src/common/impl/netif_haiku.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/kmod_nosupport.c
        src/common/haiku/version.cpp
        src/detection/battery/battery_haiku.c
        src/detection/bios/bios_windows.c
        src/detection/board/board_windows.c
        src/detection/bootmgr/bootmgr_haiku.cpp
        src/detection/brightness/brightness_haiku.cpp
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_windows.c
        src/detection/cpu/cpu_haiku.c
        src/detection/cpucache/cpucache_shared.c
        src/detection/cpuusage/cpuusage_haiku.c
        src/detection/cursor/cursor_nosupport.c
        src/detection/bluetooth/bluetooth_haiku.cpp
        src/detection/bluetoothradio/bluetoothradio_nosupport.c
        src/detection/codec/codec_linux.c
        src/detection/disk/disk_haiku.cpp
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_haiku.c
        src/detection/physicalmemory/physicalmemory_shared.c
        src/detection/diskio/diskio_nosupport.c
        src/detection/displayserver/displayserver_haiku.cpp
        src/detection/font/font_haiku.cpp
        src/detection/gpu/gpu_haiku.c
        src/detection/gpu/gpu_pci.c
        src/detection/gtk_qt/gtk.c
        src/detection/host/host_windows.c
        src/detection/icons/icons_nosupport.c
        src/detection/initsystem/initsystem_haiku.c
        src/detection/input/input_haiku.cpp
        src/detection/libc/libc_nosupport.c
        src/detection/lm/lm_nosupport.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/gamepad/gamepad_haiku.cpp
        src/detection/media/media_linux.c
        src/detection/memory/memory_haiku.c
        src/detection/netio/netio_haiku.cpp
        src/detection/opengl/opengl_haiku.cpp
        src/detection/os/os_haiku.c
        src/detection/packages/packages_haiku.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_nosupport.c
        src/detection/processes/processes_haiku.c
        src/detection/gtk_qt/qt.c
        src/detection/sound/sound_haiku.cpp
        src/detection/swap/swap_haiku.c
        src/detection/terminalfont/terminalfont_linux.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_nosupport.c
        src/detection/top/top_haiku.c
        src/detection/tpm/tpm_nosupport.c
        src/detection/npu/npu_nosupport.c
        src/detection/uptime/uptime_haiku.c
        src/detection/users/users_linux.c
        src/detection/wallpaper/wallpaper_haiku.cpp
        src/detection/wifi/wifi_haiku.cpp
        src/detection/wm/wm_nosupport.c
        src/detection/de/de_nosupport.c
        src/detection/wmtheme/wmtheme_haiku.cpp
        src/detection/camera/camera_nosupport.c
    )
    set(CMAKE_REQUIRED_LIBRARIES ${CMAKE_REQUIRED_LIBRARIES} bsd)
    check_function_exists(getloadavg HAVE_GETLOADAVG)
    if(HAVE_GETLOADAVG)
        list(APPEND LIBFASTFETCH_SRC src/detection/loadavg/loadavg_sunos.c)
    else()
        list(APPEND LIBFASTFETCH_SRC src/detection/loadavg/loadavg_nosupport.c)
    endif()
elseif(GNU)
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/dbus.c
        src/common/impl/io_unix.c
        src/common/impl/netif_gnu.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/kmod_nosupport.c
        src/detection/battery/battery_nosupport.c
        src/detection/bios/bios_nosupport.c
        src/detection/board/board_nosupport.c
        src/detection/bootmgr/bootmgr_nosupport.c
        src/detection/brightness/brightness_nosupport.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_nosupport.c
        src/detection/cpu/cpu_linux.c
        src/detection/cpucache/cpucache_nosupport.c
        src/detection/cpuusage/cpuusage_linux.c
        src/detection/cursor/cursor_linux.c
        src/detection/bluetooth/bluetooth_linux.c
        src/detection/bluetoothradio/bluetoothradio_linux.c
        src/detection/codec/codec_linux.c
        src/detection/disk/disk_linux.c
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_nosupport.c
        src/detection/physicalmemory/physicalmemory_nosupport.c
        src/detection/diskio/diskio_nosupport.c
        src/detection/displayserver/linux/displayserver_linux.c
        src/detection/displayserver/linux/wayland/wayland.c
        src/detection/displayserver/linux/wayland/mutter.c
        src/detection/displayserver/linux/common.c
        src/detection/displayserver/linux/drm.c
        src/detection/displayserver/linux/wmde.c
        src/detection/displayserver/linux/xcb.c
        src/detection/displayserver/linux/xlib.c
        src/detection/font/font_linux.c
        src/detection/gpu/gpu_gnu.c
        src/detection/gpu/gpu_pci.c
        src/detection/gtk_qt/gtk.c
        src/detection/host/host_nosupport.c
        src/detection/icons/icons_linux.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_nosupport.c
        src/detection/libc/libc_linux.c
        src/detection/lm/lm_linux.c
        src/detection/loadavg/loadavg_sunos.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_linux.c
        src/detection/gamepad/gamepad_nosupport.c
        src/detection/media/media_linux.c
        src/detection/memory/memory_linux.c
        src/detection/netio/netio_nosupport.c
        src/detection/opengl/opengl_linux.c
        src/detection/os/os_linux.c
        src/detection/packages/packages_linux.c
        src/detection/packages/packages_nix.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_nosupport.c
        src/detection/processes/processes_gnu.c
        src/detection/gtk_qt/qt.c
        src/detection/sound/sound_linux.c
        src/detection/swap/swap_linux.c
        src/detection/terminalfont/terminalfont_linux.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_linux.c
        src/detection/top/top_gnu.c
        src/detection/tpm/tpm_nosupport.c
        src/detection/npu/npu_nosupport.c
        src/detection/uptime/uptime_linux.c
        src/detection/users/users_linux.c
        src/detection/wallpaper/wallpaper_linux.c
        src/detection/wifi/wifi_nosupport.c
        src/detection/wm/wm_linux.c
        src/detection/de/de_linux.c
        src/detection/wmtheme/wmtheme_linux.c
        src/detection/camera/camera_nosupport.c
   )
elseif(AIX)
    if(NOT CMAKE_SIZEOF_VOID_P EQUAL 8)
        message(FATAL_ERROR "Only 64-bit builds are supported on AIX (OBJECT_MODE=64, -maix64)")
    endif()
    list(APPEND LIBFASTFETCH_SRC
        src/common/impl/io_unix.c
        src/common/impl/netif_bsd.c
        src/common/impl/networking_linux.c
        src/common/impl/processing_linux.c
        src/common/impl/FFPlatform_unix.c
        src/common/impl/binary_linux.c
        src/common/impl/kmod_nosupport.c
        src/detection/battery/battery_nosupport.c
        src/detection/bios/bios_aix.c
        src/detection/board/board_nosupport.c
        src/detection/bootmgr/bootmgr_nosupport.c
        src/detection/brightness/brightness_nosupport.c
        src/detection/btrfs/btrfs_nosupport.c
        src/detection/chassis/chassis_nosupport.c
        src/detection/cpu/cpu_aix.c
        src/detection/cpucache/cpucache_aix.c
        src/detection/cpuusage/cpuusage_aix.c
        src/detection/cursor/cursor_nosupport.c
        src/detection/bluetooth/bluetooth_nosupport.c
        src/detection/bluetoothradio/bluetoothradio_nosupport.c
        src/detection/codec/codec_nosupport.c
        src/detection/disk/disk_aix.c
        src/detection/dns/dns_linux.c
        src/detection/physicaldisk/physicaldisk_aix.c
        src/detection/physicalmemory/physicalmemory_nosupport.c
        src/detection/diskio/diskio_aix.c
        src/detection/displayserver/displayserver_nosupport.c
        src/detection/font/font_nosupport.c
        src/detection/gpu/gpu_nosupport.c
        src/detection/host/host_aix.c
        src/detection/icons/icons_nosupport.c
        src/detection/initsystem/initsystem_linux.c
        src/detection/input/input_nosupport.c
        src/detection/libc/libc_nosupport.c
        src/detection/lm/lm_nosupport.c
        src/detection/loadavg/loadavg_aix.c
        src/detection/locale/locale_linux.c
        src/detection/localip/localip_aix.c
        src/detection/gamepad/gamepad_nosupport.c
        src/detection/media/media_nosupport.c
        src/detection/memory/memory_aix.c
        src/detection/netio/netio_aix.c
        src/detection/opengl/opengl_nosupport.c
        src/detection/os/os_aix.c
        src/detection/packages/packages_aix.c
        src/detection/poweradapter/poweradapter_nosupport.c
        src/detection/powerprofile/powerprofile_nosupport.c
        src/detection/processes/processes_aix.c
        src/detection/sound/sound_nosupport.c
        src/detection/swap/swap_aix.c
        src/detection/terminalfont/terminalfont_linux.c
        src/detection/terminalshell/terminalshell_linux.c
        src/detection/terminalsize/terminalsize_linux.c
        src/detection/theme/theme_nosupport.c
        src/detection/top/top_aix.c
        src/detection/tpm/tpm_nosupport.c
        src/detection/npu/npu_nosupport.c
        src/detection/uptime/uptime_aix.c
        src/detection/users/users_aix.c
        src/detection/wallpaper/wallpaper_nosupport.c
        src/detection/wifi/wifi_nosupport.c
        src/detection/wm/wm_nosupport.c
        src/detection/de/de_nosupport.c
        src/detection/wmtheme/wmtheme_nosupport.c
        src/detection/camera/camera_nosupport.c
    )
endif()

if(ENABLE_TRACER)
    message(STATUS "Tracer is enabled")
    list(APPEND LIBFASTFETCH_SRC src/common/impl/tracer.c)
    if(CMAKE_C_COMPILER_ID MATCHES "Clang" AND NOT CMAKE_BUILD_TYPE STREQUAL "Debug")
        set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -finstrument-functions-after-inlining")
    else()
        set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -finstrument-functions -Dinline=\"__attribute__((no_instrument_function)) inline\"")
    endif()
    if(NOT WIN32)
        set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -rdynamic")
    elseif(CMAKE_C_COMPILER_ID MATCHES "Clang")
        set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -gcodeview -fuse-ld=lld")
        set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,--pdb=${CMAKE_BINARY_DIR}/fastfetch.pdb")
    endif()
endif()

# Proprietary GPU driver APIs
if(LINUX OR FreeBSD OR WIN32)
    list(APPEND LIBFASTFETCH_SRC src/detection/gpu/gpu_nvidia.c)
    list(APPEND LIBFASTFETCH_SRC src/detection/gpu/gpu_mthreads.c)
endif()
if(WIN32)
    list(APPEND LIBFASTFETCH_SRC src/detection/gpu/gpu_intel.c)
    list(APPEND LIBFASTFETCH_SRC src/detection/gpu/gpu_amd.c)

    if(CMAKE_CXX_COMPILER_ID STREQUAL "GNU")
        message(STATUS "WinRT support is disabled due to known issues with g++")
        set(HAVE_WINRT FALSE)
    else()
        include(CheckIncludeFileCXX)
        CHECK_INCLUDE_FILE_CXX("winrt/Windows.Foundation.h" HAVE_WINRT)
        if(HAVE_WINRT)
            message(STATUS "WinRT headers are available, media detection will be enabled")
        else()
            message(WARNING "WinRT headers are NOT available, media detection will be disabled")
        endif()
    endif()
endif()
if(NOT WIN32)
    check_function_exists(pipe2 HAVE_PIPE2)
endif()
check_function_exists(memrchr HAVE_MEMRCHR)
if(NOT HAVE_MEMRCHR)
    list(APPEND LIBFASTFETCH_SRC src/common/impl/memrchr.c)
endif()
if(NOT WIN32) # `strcasestr` is mapped to `StrStrIA` there
    check_function_exists(strcasestr HAVE_STRCASESTR)
    if(NOT HAVE_STRCASESTR)
        list(APPEND LIBFASTFETCH_SRC src/common/impl/strcasestr.c)
    endif()
    check_function_exists(vasprintf HAVE_VASPRINTF)
    if(NOT HAVE_VASPRINTF)
        list(APPEND LIBFASTFETCH_SRC src/common/impl/vasprintf.c)
    endif()
endif()
if(ENABLE_WCWIDTH)
    list(APPEND LIBFASTFETCH_SRC src/common/impl/wcwidth.c)
endif()

if(ENABLE_SYSTEM_YYJSON)
    find_package(yyjson)
    if(yyjson_FOUND)
        message(STATUS "System provided yyjson is used")
    else()
        message(FATAL_ERROR "ENABLE_SYSTEM_YYJSON is set but system provided yyjson is not found")
    endif()
else()
    list(APPEND LIBFASTFETCH_SRC
        src/3rdparty/yyjson/yyjson.c
    )
endif()

if(ENABLE_SIXEL)
    set(FF_SIXEL_SRC
        src/3rdparty/sixel/allocator.c
        src/3rdparty/sixel/dither.c
        src/3rdparty/sixel/output.c
        src/3rdparty/sixel/pixelformat.c
        src/3rdparty/sixel/quant.c
        src/3rdparty/sixel/status.c
        src/3rdparty/sixel/tosixel.c
    )
    list(APPEND LIBFASTFETCH_SRC ${FF_SIXEL_SRC})

    set_source_files_properties(${FF_SIXEL_SRC} PROPERTIES COMPILE_OPTIONS "-Wno-conversion")
endif()

add_library(libfastfetch OBJECT
    ${LIBFASTFETCH_SRC}
)

foreach(FF_MODULE_DIR ${FF_MODULE_DIRS})
    string(TOUPPER "${FF_MODULE_DIR}" FF_MODULE_UPPER)
    if(MODULE_DISABLE_${FF_MODULE_UPPER})
        target_compile_definitions(libfastfetch PUBLIC FF_MODULE_DISABLE_${FF_MODULE_UPPER}=1)
    endif()
endforeach()

include(CheckCSourceCompiles)
check_c_source_compiles("int main(void){int arr[1];return _Countof(arr);}" COMPILER_SUPPORTS_COUNT_OF)
if(COMPILER_SUPPORTS_COUNT_OF)
    message(STATUS "C2Y _Countof is supported by the compiler")
    target_compile_definitions(libfastfetch PUBLIC FF_SUPPORTS_COUNT_OF=1)
else()
    message(STATUS "C2Y _Countof is NOT supported by the compiler")
endif()

# Test C23 compiler support
check_c_source_compiles("enum my_enum: long{MY_ENUM_ZERO}; void test(void*p){} int main(int,const char**){[[gnu::cleanup(test)]] void* x=(void*)0; return (int)MY_ENUM_ZERO;}" COMPILER_SUPPORTS_C23)
if(NOT COMPILER_SUPPORTS_C23)
    message(FATAL_ERROR "Compiler does not support C23. Please use a newer compiler.")
endif()

# A hack for Clang 16, which supports most C23 features we use except for the `nullptr` keyword.
check_c_source_compiles("int main(void){int v=0; int* p=nullptr; return p==nullptr ? v : 0;}" COMPILER_SUPPORTS_NULLPTR)
if(NOT COMPILER_SUPPORTS_NULLPTR)
    message(WARNING "Compiler does not support C23 'nullptr' keyword. A workaround will be applied.")
    target_compile_definitions(libfastfetch PUBLIC $<$<COMPILE_LANGUAGE:C>:nullptr=NULL>)
endif()

# A hack for AppleClang 17, which supports most C23 features we use except for the `auto` keyword.
# See https://github.com/Homebrew/homebrew-core/pull/297403
check_c_source_compiles("int main(void){auto v = 12.34; return (int)v;}" COMPILER_SUPPORTS_AUTO)
if(NOT COMPILER_SUPPORTS_AUTO)
    message(WARNING "Compiler does not support C23 'auto' keyword. A workaround will be applied.")
    target_compile_definitions(libfastfetch PUBLIC $<$<COMPILE_LANGUAGE:C>:auto=__auto_type>)
endif()

# A hack for Clang 15 (the compiler shipped in the OHOS NDK), which supports most C23 features we
# use except for the `alignas` keyword.
check_c_source_compiles("int main(void){alignas(8) char c = 0; return c;}" COMPILER_SUPPORTS_ALIGNAS)
if(NOT COMPILER_SUPPORTS_ALIGNAS)
    message(WARNING "Compiler does not support C23 'alignas' keyword. A workaround will be applied.")
    target_compile_definitions(libfastfetch PUBLIC $<$<COMPILE_LANGUAGE:C>:alignas=_Alignas>)
endif()

if(yyjson_FOUND)
    target_compile_definitions(libfastfetch PUBLIC FF_USE_SYSTEM_YYJSON=1)
    target_link_libraries(libfastfetch PUBLIC yyjson::yyjson)
    # `target_link_libraries(yyjson::yyjson)` sets rpath implicitly
endif()

# Used for dlopen finding dylibs installed by package managers
# `/opt/homebrew/lib`, `/usr/local/lib` and `/opt/local/lib` are not on the
# dlopen search path by default
if(APPLE AND BINARY_LINK_TYPE STREQUAL "dlopen")
    set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,-rpath,/opt/homebrew/lib -Wl,-rpath,/usr/local/lib -Wl,-rpath,/opt/local/lib")
endif()

# Termux installs the libraries fastfetch dlopens -- freetype among them -- under TARGET_DIR_ROOT, which
# is not on the Android linker's default search path (DT_RUNPATH, LD_LIBRARY_PATH and the default
# namespace). Termux's own clang injects -rpath=$PREFIX/lib into every binary it links, so a build made
# inside Termux finds them; a plain NDK build, which is what the CI does, does not.
if(ANDROID)
    if(CMAKE_SIZEOF_VOID_P EQUAL 8)
        set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,-rpath,${TARGET_DIR_ROOT}/lib -Wl,-rpath,/vendor/lib64 -Wl,-rpath,/system/lib64")
    else()
        set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,-rpath,${TARGET_DIR_ROOT}/lib -Wl,-rpath,/vendor/lib -Wl,-rpath,/system/lib")
    endif()
endif()

if(LINUX AND EXISTS "/lib/ld-musl-${CMAKE_HOST_SYSTEM_PROCESSOR}.so.1")
    execute_process(COMMAND "/lib/ld-musl-${CMAKE_HOST_SYSTEM_PROCESSOR}.so.1"
                    ERROR_VARIABLE LD_MUSL_RESULT)
    if("${LD_MUSL_RESULT}" MATCHES "Version ([0-9]+\\.[0-9]+\\.[0-9]+)")
        target_compile_definitions(libfastfetch PUBLIC FF_MUSL_VERSION="${CMAKE_MATCH_1}")
    endif()
endif()
if(APPLE AND NOT iOS AND EXISTS "/usr/bin/otool") # The libSystem of the build host is not the one on the device
    execute_process(COMMAND /usr/bin/otool -L /usr/bin/otool
                    OUTPUT_VARIABLE OTOOL_OTOOL_RESULT)
    if("${OTOOL_OTOOL_RESULT}" MATCHES "libSystem\\.B\\.dylib \\(.*current version ([0-9]+\\.[0-9]+\\.[0-9]+)\\)")
        target_compile_definitions(libfastfetch PUBLIC FF_LIBSYSTEM_VERSION="${CMAKE_MATCH_1}")
    endif()
endif()
if(FreeBSD AND NOT DragonFly AND EXISTS "/usr/bin/objdump")
    execute_process(COMMAND /bin/sh -c "/usr/bin/objdump -T /lib/libc.so.* | grep 'FBSD_[0-9][0-9]*\\.[0-9][0-9]*' -o | sort -Vru | head -1"
                    OUTPUT_VARIABLE OBJDUMP_T_RESULT)
    if("${OBJDUMP_T_RESULT}" MATCHES "FBSD_([0-9]+\\.[0-9]+)")
        message(STATUS "Found FBSD ${CMAKE_MATCH_1}")
        target_compile_definitions(libfastfetch PUBLIC FF_FBSD_VERSION="${CMAKE_MATCH_1}")
    endif()
elseif(FreeBSD AND NOT DragonFly AND EXISTS "/usr/local/bin/objdump")
    execute_process(COMMAND /bin/sh -c "/usr/local/bin/objdump -T /lib/libc.so.* | grep 'FBSD_[0-9][0-9]*\\.[0-9][0-9]*' -o | sort -Vru | head -1"
                    OUTPUT_VARIABLE OBJDUMP_T_RESULT)
    if("${OBJDUMP_T_RESULT}" MATCHES "FBSD_([0-9]+\\.[0-9]+)")
        message(STATUS "Found FBSD ${CMAKE_MATCH_1}")
        target_compile_definitions(libfastfetch PUBLIC FF_FBSD_VERSION="${CMAKE_MATCH_1}")
    endif()
elseif(DragonFly AND EXISTS "/usr/local/bin/objdump")
    execute_process(COMMAND /bin/sh -c "/usr/local/bin/objdump -T /lib/libc.so.* | grep 'DF[0-9][0-9]*\\.[0-9][0-9]*' -o | sort -Vru | head -1"
                    OUTPUT_VARIABLE OBJDUMP_T_RESULT)
    if("${OBJDUMP_T_RESULT}" MATCHES "DF([0-9]+\\.[0-9]+)")
        message(STATUS "Found DF ${CMAKE_MATCH_1}")
        target_compile_definitions(libfastfetch PUBLIC FF_DF_VERSION="${CMAKE_MATCH_1}")
    endif()
endif()

if(LINUX)
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE _XOPEN_SOURCE _ATFILE_SOURCE __STDC_WANT_LIB_EXT1__ _FILE_OFFSET_BITS=64 _TIME_BITS=64) # "$<$<CONFIG:Release>:_FORTIFY_SOURCE=3>"
elseif(ANDROID)
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE _XOPEN_SOURCE _FILE_OFFSET_BITS=64 "$<$<CONFIG:DEBUG>:__BIONIC_FORTIFY>" "$<$<CONFIG:DEBUG>:__BIONIC_FORTIFY_RUNTIME_CHECKS_ENABLED>")
elseif(OHOS)
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE _XOPEN_SOURCE _ATFILE_SOURCE __STDC_WANT_LIB_EXT1__ _FILE_OFFSET_BITS=64 _TIME_BITS=64)
elseif(WIN32)
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE WIN32_LEAN_AND_MEAN WINRT_LEAN_AND_MEAN _WIN32_WINNT=0x0A00 NOMINMAX UNICODE) # "$<$<CONFIG:Release>:_FORTIFY_SOURCE=3>"
elseif(APPLE)
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE _XOPEN_SOURCE __STDC_WANT_LIB_EXT1__ _FILE_OFFSET_BITS=64 _DARWIN_C_SOURCE)
elseif(OpenBSD)
    target_compile_definitions(libfastfetch PUBLIC _XOPEN_SOURCE=700 _FILE_OFFSET_BITS=64 _BSD_SOURCE)
    set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,-rpath,/usr/X11R6/lib") # detect x11 lib path automatically
elseif(DragonFly)
    target_compile_definitions(libfastfetch PUBLIC __FreeBSD__)
elseif(SunOS)
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE __STDC_WANT_LIB_EXT1__ _FILE_OFFSET_BITS=64 __EXTENSIONS__ _POSIX_C_SOURCE)
elseif(NetBSD)
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE)
    set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -Wno-char-subscripts")
    set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} -Wl,-rpath,/usr/X11R7/lib -Wl,-rpath,/usr/pkg/lib") # ditto
elseif(Haiku)
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE)
elseif(GNU)
    # On Hurd PATH_MAX is not defined. Set an arbitrary limit as workaround.
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE PATH_MAX=4096 O_PATH=O_NORW)
elseif(AIX)
    target_compile_definitions(libfastfetch PUBLIC _GNU_SOURCE _ALL_SOURCE)
endif()

if(APPLE)
    if(ENABLE_APPLE_MEMSIZE_USABLE)
        target_compile_definitions(libfastfetch PUBLIC FF_APPLE_MEMSIZE_USABLE=1)
    else()
        target_compile_definitions(libfastfetch PUBLIC FF_APPLE_MEMSIZE_USABLE=0)
    endif()
endif()

if(WIN32)
    check_function_exists(_msize HAVE_MSVC_MSIZE)
    if(HAVE_MSVC_MSIZE)
        target_compile_definitions(libfastfetch PUBLIC FF_HAVE_MSVC_MSIZE=1)
    endif()

    if(ENABLE_WIN81_COMPAT)
        target_compile_definitions(libfastfetch PUBLIC FF_WIN81_COMPAT=1)
    else()
        target_compile_definitions(libfastfetch PUBLIC FF_WIN81_COMPAT=0)
    endif()
else()
    check_function_exists(malloc_usable_size HAVE_MALLOC_USABLE_SIZE)
    if(HAVE_MALLOC_USABLE_SIZE)
        target_compile_definitions(libfastfetch PUBLIC FF_HAVE_MALLOC_USABLE_SIZE=1)
    else()
        check_function_exists(malloc_size HAVE_MALLOC_SIZE)
        if(HAVE_MALLOC_SIZE)
            target_compile_definitions(libfastfetch PUBLIC FF_HAVE_MALLOC_SIZE=1)
        endif()
    endif()
endif()

if(FreeBSD OR OpenBSD OR NetBSD)
    include(CheckStructHasMember)
    set(CMAKE_REQUIRED_DEFINITIONS "-D_IFI_OQDROPS=1")
    CHECK_STRUCT_HAS_MEMBER("struct if_data" ifi_oqdrops net/if.h HAVE_IFI_OQDROPS LANGUAGE C)
    if(HAVE_IFI_OQDROPS)
    target_compile_definitions(libfastfetch PUBLIC _IFI_OQDROPS FF_HAVE_IFI_OQDROPS)
    endif()
    unset(CMAKE_REQUIRED_DEFINITIONS)
endif()

if(OpenBSD)
    check_symbol_exists("getexecpath" "unistd.h" HAVE_GETEXECPATH)
    if(HAVE_GETEXECPATH)
        target_compile_definitions(libfastfetch PUBLIC FF_HAVE_GETEXECPATH=1)
    endif()
endif()

if(HAVE_PIPE2)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_PIPE2)
endif()

if(NOT "${CUSTOM_PCI_IDS_PATH}" STREQUAL "")
    message(STATUS "Custom file path of pci.ids: ${CUSTOM_PCI_IDS_PATH}")
    target_compile_definitions(libfastfetch PUBLIC FF_CUSTOM_PCI_IDS_PATH=${CUSTOM_PCI_IDS_PATH})
endif()
if(NOT "${CUSTOM_AMDGPU_IDS_PATH}" STREQUAL "")
    message(STATUS "Custom file path of amdgpu.ids: ${CUSTOM_AMDGPU_IDS_PATH}")
    target_compile_definitions(libfastfetch PUBLIC FF_CUSTOM_AMDGPU_IDS_PATH=${CUSTOM_AMDGPU_IDS_PATH})
endif()
if(NOT "${CUSTOM_OS_RELEASE_PATH}" STREQUAL "")
    message(STATUS "Custom file path of os_release: ${CUSTOM_OS_RELEASE_PATH}")
    target_compile_definitions(libfastfetch PUBLIC FF_CUSTOM_OS_RELEASE_PATH=${CUSTOM_OS_RELEASE_PATH})
endif()
if(NOT "${CUSTOM_LSB_RELEASE_PATH}" STREQUAL "")
    message(STATUS "Custom file path of lsb_release: ${CUSTOM_LSB_RELEASE_PATH}")
    target_compile_definitions(libfastfetch PUBLIC FF_CUSTOM_LSB_RELEASE_PATH=${CUSTOM_LSB_RELEASE_PATH})
endif()

if(NOT BINARY_LINK_TYPE STREQUAL "dlopen")
    message(STATUS "Enabling custom link type: ${BINARY_LINK_TYPE}")
    target_compile_definitions(libfastfetch PUBLIC FF_DISABLE_DLOPEN=1)
endif()

function(ff_lib_enable VARNAME PKGCONFIG_NAMES CMAKE_NAME) # [CMAKE_TARGET_NAME]
    if(NOT ENABLE_${VARNAME})
        return()
    endif()

    if(PKG_CONFIG_FOUND)
        pkg_search_module(${VARNAME} QUIET ${PKGCONFIG_NAMES})
        if(${VARNAME}_FOUND)
            set(${VARNAME}_FOUND "pkg-config")

            # Loader packages may ship the .pc file without the headers, e.g. vulkan-icd-loader
            # and ocl-icd on Arch Linux.
            if(DEFINED FF_${VARNAME}_HEADER)
                set(_FF_REQUIRED_INCLUDES_SAVED ${CMAKE_REQUIRED_INCLUDES})
                set(CMAKE_REQUIRED_INCLUDES ${${VARNAME}_INCLUDE_DIRS})
                # Always recheck, as headers may have been removed since the last configure
                unset(HAVE_${VARNAME}_HEADER CACHE)
                CHECK_INCLUDE_FILE("${FF_${VARNAME}_HEADER}" HAVE_${VARNAME}_HEADER)
                set(CMAKE_REQUIRED_INCLUDES ${_FF_REQUIRED_INCLUDES_SAVED})
                unset(_FF_REQUIRED_INCLUDES_SAVED)
                if(NOT HAVE_${VARNAME}_HEADER)
                    set(${VARNAME}_FOUND FALSE)
                    set(${VARNAME}_INCLUDE_DIRS "") # Let find_package below fill it
                endif()
            endif()
        endif()
    endif()

    if(NOT ${VARNAME}_FOUND)
        find_package(${CMAKE_NAME} QUIET)

        set(${VARNAME}_FOUND ${${CMAKE_NAME}_FOUND})
        if(${VARNAME}_FOUND)
            set(${VARNAME}_FOUND "CMake")

            # Some CMake packages (e.g. quickjs) are target-based only and
            # don't expose *_INCLUDE_DIRS/*_LIBRARIES variables.
            if(ARGC GREATER 3)
                set(_FF_CMAKE_TARGET ${ARGV3})
                if(NOT _FF_CMAKE_TARGET STREQUAL "")
                    if(NOT DEFINED ${VARNAME}_INCLUDE_DIRS OR "${${VARNAME}_INCLUDE_DIRS}" STREQUAL "")
                        get_target_property(_FF_CMAKE_TARGET_INCLUDES ${_FF_CMAKE_TARGET} INTERFACE_INCLUDE_DIRECTORIES)
                        if(_FF_CMAKE_TARGET_INCLUDES)
                            set(${VARNAME}_INCLUDE_DIRS ${_FF_CMAKE_TARGET_INCLUDES})
                        endif()
                    endif()

                    if(NOT DEFINED ${VARNAME}_LIBRARIES OR "${${VARNAME}_LIBRARIES}" STREQUAL "")
                        get_target_property(_FF_CMAKE_TARGET_LIBRARIES ${_FF_CMAKE_TARGET} INTERFACE_LINK_LIBRARIES)
                        if(_FF_CMAKE_TARGET_LIBRARIES)
                            set(${VARNAME}_LIBRARIES ${_FF_CMAKE_TARGET_LIBRARIES})
                        else()
                            set(${VARNAME}_LIBRARIES ${_FF_CMAKE_TARGET})
                        endif()
                    endif()

                    if(NOT BINARY_LINK_TYPE STREQUAL "dlopen")
                        # INTERFACE_LINK_LIBRARIES doesn't expose libvarname.a
                        target_link_libraries(libfastfetch PRIVATE ${_FF_CMAKE_TARGET})
                    endif()
                endif()
            else()
                # find_package modules disagree on how they name their result variables. Newer ones
                # export <PackageName>_* (FindVulkan sets Vulkan_INCLUDE_DIRS), but older ones only
                # set the upper-case form: FindFreetype sets FREETYPE_INCLUDE_DIRS and
                # FREETYPE_LIBRARIES and has no Freetype_INCLUDE_DIRS at all. Assigning
                # unconditionally would therefore wipe the include path the module had just
                # provided, and the package would be "found" with nothing to compile against.
                # Fill in only the gaps.
                foreach(_FF_SUFFIX INCLUDE_DIRS LIBRARIES CFLAGS_OTHER)
                    if(NOT DEFINED ${VARNAME}_${_FF_SUFFIX} OR "${${VARNAME}_${_FF_SUFFIX}}" STREQUAL "")
                        set(${VARNAME}_${_FF_SUFFIX} ${${CMAKE_NAME}_${_FF_SUFFIX}})
                    endif()
                endforeach()
            endif()
        endif()
    endif()

    if(NOT ${VARNAME}_FOUND)
        message(STATUS "Library: missing: ${VARNAME}")
        return()
    endif()

    message(STATUS "Library: found ${VARNAME} by ${${VARNAME}_FOUND}")

    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_${VARNAME}=1)
    target_include_directories(libfastfetch PRIVATE ${${VARNAME}_INCLUDE_DIRS})

    if(NOT BINARY_LINK_TYPE STREQUAL "dlopen")
        target_link_directories(libfastfetch PRIVATE ${${VARNAME}_LIBRARY_DIRS})
        target_link_libraries(libfastfetch PRIVATE ${${VARNAME}_LIBRARIES})
    endif()

    foreach(FLAG ${${VARNAME}_CFLAGS_OTHER})
        if(FLAG MATCHES "-D.*")
            string(SUBSTRING ${FLAG} 2 -1 FLAG)
            target_compile_definitions(libfastfetch PUBLIC ${FLAG})
        endif()
    endforeach()
endfunction()

set(FF_VULKAN_HEADER "vulkan/vulkan.h")
ff_lib_enable(VULKAN
    "vulkan"
    "Vulkan"
)
ff_lib_enable(WAYLAND
    "wayland-client"
    "WaylandClient"
)
ff_lib_enable(XCB_RANDR
    "xcb-randr"
    "XcbRandr"
)
ff_lib_enable(XRANDR
    "xrandr"
    "XRandr"
)
ff_lib_enable(DRM
    "libdrm"
    "Libdrm"
)

include(CheckStructHasMember)
if(DRM_FOUND)
    set(CMAKE_REQUIRED_INCLUDES ${DRM_INCLUDE_DIRS})
    CHECK_STRUCT_HAS_MEMBER("struct drm_amdgpu_info_device" pcie_gen "amdgpu_drm.h" HAVE_DRM_AMDGPU_PCIE_GEN LANGUAGE C)
else()
    CHECK_STRUCT_HAS_MEMBER("struct drm_amdgpu_info_device" pcie_gen "drm/amdgpu_drm.h" HAVE_DRM_AMDGPU_PCIE_GEN LANGUAGE C)
endif()
unset(CMAKE_REQUIRED_INCLUDES)
if(HAVE_DRM_AMDGPU_PCIE_GEN)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_DRM_AMDGPU_PCIE_GEN=1)
endif()

ff_lib_enable(VADRM
    "libva-drm"
    "Libva-drm"
)
ff_lib_enable(VAX11
    "libva-x11"
    "Libva-x11"
)
ff_lib_enable(VDPAU
    "vdpau"
    "vdpau"
)
ff_lib_enable(GIO
    "gio-2.0"
    "GIO"
)
ff_lib_enable(DCONF
    "dconf"
    "DConf"
)
ff_lib_enable(EET
    "eet"
    "Eet"
)
ff_lib_enable(DBUS
    "dbus-1"
    "DBus"
)
ff_lib_enable(SQLITE3
    "sqlite3"
    "SQLite3"
)
ff_lib_enable(RPM
    "rpm"
    "RPM"
)
ff_lib_enable(IMAGEMAGICK7
    "MagickCore-7.Q16HDRI;MagickCore-7.Q16;MagickCore-7;/usr/lib/imagemagick7/pkgconfig/MagickCore-7.Q16HDRI.pc;/usr/lib/imagemagick7/pkgconfig/MagickCore-7.Q16.pc;/usr/lib/imagemagick7/pkgconfig/MagickCore-7.pc"
    "ImageMagick7"
)
ff_lib_enable(IMAGEMAGICK6
    "MagickCore-6.Q16HDRI;MagickCore-6.Q16;MagickCore-6;/usr/lib/imagemagick6/pkgconfig/MagickCore-6.Q16HDRI.pc;/usr/lib/imagemagick6/pkgconfig/MagickCore-6.Q16.pc;/usr/lib/imagemagick6/pkgconfig/MagickCore-6.pc"
    "ImageMagick6"
)
ff_lib_enable(ZLIB
    "zlib"
    "ZLIB"
)
ff_lib_enable(CHAFA
    "chafa>=1.10"
    "Chafa"
)
ff_lib_enable(EGL
    "egl"
    "EGL"
)
if(NOT OpenBSD AND NOT NetBSD)
    ff_lib_enable(GLX
        "glx"
        "GLX"
    )
else()
    ff_lib_enable(GLX
        "gl"
        "GL"
    )
endif()
set(FF_OPENCL_HEADER "CL/cl.h")
ff_lib_enable(OPENCL
    "OpenCL"
    "OpenCL"
)
# `Freetype` is the module CMake ships (Modules/FindFreetype.cmake); there is no FindFreeType2, so
# this name never resolved and only pkg-config could ever turn freetype on.
ff_lib_enable(FREETYPE
    "freetype2"
    "Freetype"
)
ff_lib_enable(ELF
    "libelf"
    "libelf"
)
# xcb-randr and xrandr only list libxcb and libX11 in Requires.private, but
# fastfetch calls into them directly, so link them explicitly.
if(NOT BINARY_LINK_TYPE STREQUAL "dlopen" AND PKG_CONFIG_FOUND)
    if(XCB_RANDR_FOUND)
        pkg_check_modules(XCB QUIET xcb)
        target_link_directories(libfastfetch PRIVATE ${XCB_LIBRARY_DIRS})
        target_link_libraries(libfastfetch PRIVATE ${XCB_LIBRARIES})
    endif()
    if(XRANDR_FOUND OR GLX_FOUND OR VAX11_FOUND)
        pkg_check_modules(X11 QUIET x11)
        target_link_directories(libfastfetch PRIVATE ${X11_LIBRARY_DIRS})
        target_link_libraries(libfastfetch PRIVATE ${X11_LIBRARIES})
    endif()
endif()
if(ENABLE_LUA)
    # Lua is a special case since its CMake config does not follow the usual pattern
    # Require at least 5.3 so FindLua skips an older unversioned Lua (e.g. 5.2 in
    # /usr/include) and searches the versioned header and library paths instead
    find_package(Lua 5.3 QUIET)
    if(Lua_FOUND AND NOT DEFINED Lua_VERSION) # For CMake 4.2- compatible
        set(Lua_VERSION ${LUA_VERSION_STRING})
        set(Lua_VERSION_MAJOR ${LUA_VERSION_MAJOR})
        set(Lua_VERSION_MINOR ${LUA_VERSION_MINOR})
    endif()
    if(Lua_FOUND)
        if((NOT Lua_VERSION_MAJOR EQUAL 5) OR Lua_VERSION_MINOR LESS 3 OR Lua_VERSION_MINOR GREATER 5)
            message(STATUS "Library: Lua version ${Lua_VERSION} is not supported, requires 5.3-5.5")
            unset(Lua_FOUND)
        else()
            target_compile_definitions(libfastfetch PUBLIC FF_HAVE_LUA=1)
            target_include_directories(libfastfetch PUBLIC ${LUA_INCLUDE_DIR})

            if(NOT BINARY_LINK_TYPE STREQUAL "dlopen")
                target_link_libraries(libfastfetch PRIVATE ${LUA_LIBRARIES})
            endif()
            message(STATUS "Library: found LUA ${Lua_VERSION} by CMake")
        endif()
    else()
        message(STATUS "Library: missing: LUA")
    endif()
endif()

if(ENABLE_THREADS)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_THREADS=1)
    if(CMAKE_USE_PTHREADS_INIT) #Threads::Threads is not set for WIN32
        target_link_libraries(libfastfetch PRIVATE Threads::Threads)
    endif()
endif()

if(ENABLE_IMAGE_LOGO)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_IMAGE_LOGO=1)
endif()

if(ENABLE_EMBEDDED_PCIIDS)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_EMBEDDED_PCIIDS=1)
endif()
if(ENABLE_EMBEDDED_AMDGPUIDS)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_EMBEDDED_AMDGPUIDS=1)
endif()
if(ENABLE_LIBZFS)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_LIBZFS=1)

    if(NOT BINARY_LINK_TYPE STREQUAL "dlopen")
        target_link_libraries(libfastfetch
            PRIVATE "zfs"
        )
    endif()
endif()
if(ENABLE_WCWIDTH)
    target_compile_definitions(libfastfetch PUBLIC FF_ENABLE_WCWIDTH=1)
endif()
if(NOT HAVE_MEMRCHR)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_CUSTOM_MEMRCHR=1)
endif()
if(NOT WIN32 AND NOT HAVE_STRCASESTR)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_CUSTOM_STRCASESTR=1)
endif()
if(NOT WIN32 AND NOT HAVE_VASPRINTF)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_CUSTOM_VASPRINTF=1)
endif()

if(LINUX)
    target_link_libraries(libfastfetch
        PRIVATE "m"
    )

    if(ENABLE_DIRECTX_HEADERS)
        if(NOT BINARY_LINK_TYPE STREQUAL "dlopen")
            target_link_libraries(libfastfetch
                PRIVATE "/usr/lib/wsl/lib/libdxcore.so"
            )
        endif()
    endif()
elseif(iOS)
    target_link_libraries(libfastfetch
        PRIVATE "-framework AVFoundation"
        PRIVATE "-framework CoreFoundation"
        PRIVATE "-framework CoreMedia"
        PRIVATE "-framework CoreServices"
        PRIVATE "-framework Foundation"
        PRIVATE "-framework VideoToolbox"
        PRIVATE "MobileGestalt"
    )
    if(NOT tvOS)
        target_link_libraries(libfastfetch
            PRIVATE "-framework AVFAudio"
            PRIVATE "-framework CoreText"
            PRIVATE "-framework GameController"
            PRIVATE "-framework IOKit"
            PRIVATE "-framework UIKit"
        )
    endif()
    if(ENABLE_IMAGE_LOGO)
        target_link_libraries(libfastfetch
            PRIVATE "-framework Accelerate"
            PRIVATE "-framework CoreGraphics"
            PRIVATE "-framework ImageIO"
        )
    endif()
elseif(APPLE)
    target_link_libraries(libfastfetch
        PRIVATE "-framework AVFoundation"
        PRIVATE "-framework Accelerate"
        PRIVATE "-framework Cocoa"
        PRIVATE "-framework CoreAudio"
        PRIVATE "-framework CoreBluetooth"
        PRIVATE "-framework CoreFoundation"
        PRIVATE "-framework CoreMedia"
        PRIVATE "-framework CoreVideo"
        PRIVATE "-framework CoreWLAN"
        PRIVATE "-framework GameController"
        PRIVATE "-framework IOBluetooth"
        PRIVATE "-framework IOKit"
        PRIVATE "-framework ImageIO"
        PRIVATE "-framework Metal"
        PRIVATE "-framework OpenCL"
        PRIVATE "-framework OpenGL"
        PRIVATE "-framework SystemConfiguration"
        PRIVATE "-framework VideoToolbox"

        PRIVATE "-F /System/Library/PrivateFrameworks"
        PRIVATE "-weak_framework DisplayServices"
        PRIVATE "-weak_framework MediaRemote"
        PRIVATE "-weak_framework SkyLight"
    )
elseif(WIN32)
    target_link_libraries(libfastfetch
        PRIVATE "gdi32"
        PRIVATE "iphlpapi"
        PRIVATE "ole32"
        PRIVATE "oleaut32"
        PRIVATE "ws2_32"
        PRIVATE "ntdll"
        PRIVATE "version"
        PRIVATE "hid"
        PRIVATE "wtsapi32"
        PRIVATE "cfgmgr32"
        PRIVATE "winbrand"
        PRIVATE "secur32"
        PRIVATE "shlwapi"
        PRIVATE "powrprof"
    )
    if(ENABLE_IMAGE_LOGO)
        # Only src/logo/image/wic.cpp uses WIC, and that file is only compiled with image logos
        # enabled (see the WIN32 source list above). Verified by building with
        # `-DENABLE_IMAGE_LOGO=OFF` and removing the library from the link line: it links and runs
        # without it, and nothing else in the tree references IWIC*.
        target_link_libraries(libfastfetch
            PRIVATE "windowscodecs"
        )
    endif()
    if(NOT ENABLE_WIN81_COMPAT)
        target_link_libraries(libfastfetch
            PRIVATE "mincore"
        )
    endif()
    if(HAVE_WINRT)
        target_link_libraries(libfastfetch
            PRIVATE "runtimeobject"
        )
    endif()
    if(ENABLE_TRACER)
        target_link_libraries(libfastfetch
            PRIVATE "dbghelp"
        )
    endif()
elseif(FreeBSD)
    target_link_libraries(libfastfetch
        PRIVATE "m"
        PRIVATE "usbhid"
        PRIVATE "bluetooth"
    )
    if(NOT DragonFly)
        target_link_libraries(libfastfetch
            PRIVATE "geom"
        )
    else()
        target_link_libraries(libfastfetch
            PRIVATE "devstat"
        )
    endif()
elseif(OpenBSD)
    target_link_libraries(libfastfetch
        PRIVATE "m"
        PRIVATE "sndio"
        PRIVATE "util"
    )
elseif(NetBSD)
    target_link_libraries(libfastfetch
        PRIVATE "bluetooth"
        PRIVATE "m"
        PRIVATE "prop"
        PRIVATE "util"
    )
elseif(SunOS)
    target_link_libraries(libfastfetch
        PRIVATE "m"
        PRIVATE "socket"
        PRIVATE "kstat"
        PRIVATE "proc"
        PRIVATE "devinfo"
    )
elseif(GNU)
    target_link_libraries(libfastfetch
        PRIVATE "m"
        PRIVATE "ps"
    )
elseif(AIX)
    target_link_libraries(libfastfetch
        PRIVATE "m"
        PRIVATE "perfstat"
        PRIVATE "odm"
        PRIVATE "cfg"
    )
elseif(ANDROID)
    target_link_libraries(libfastfetch
        PRIVATE "m"
        PRIVATE jnigraphics
        PRIVATE mediandk
        PRIVATE camera2ndk
    )
    if(ENABLE_WORDEXP)
        # https://github.com/termux/termux-packages/pull/7056
        CHECK_LIBRARY_EXISTS(-l:libandroid-wordexp.a wordexp "" HAVE_LIBANDROID_WORDEXP_STATIC)
        if(HAVE_LIBANDROID_WORDEXP_STATIC)
            target_link_libraries(libfastfetch
                PRIVATE -l:libandroid-wordexp.a
            )
            set(FF_WORDEXP_LIBRARY "-l:libandroid-wordexp.a")
        else()
            CHECK_LIBRARY_EXISTS(android-wordexp wordexp "" HAVE_LIBANDROID_WORDEXP)
            if(HAVE_LIBANDROID_WORDEXP)
                target_link_libraries(libfastfetch
                    PRIVATE android-wordexp
                )
                set(FF_WORDEXP_LIBRARY "android-wordexp")
            endif()
        endif()
    endif()

    # Three APIs are newer than the API level this build targets: AImageDecoder is 30,
    # AndroidBitmap_compress is 30, and AMediaCodec_getName / AMediaCodec_releaseName are 28.
    # fastfetch keeps running on devices below those levels, and the NDK headers mark the entry
    # points unavailable there, so they have to be weak references -- a strong reference would fail
    # the load on an older device. Guarding every use with __builtin_available() is what makes that
    # safe, and turning the guard diagnostic into an error keeps a use from slipping past it.
    #
    # Each one lives in the library that provides it, and that library is linked above:
    # AImageDecoder_* and AndroidBitmap_compress are exported by libjnigraphics.so, and
    # AMediaCodec_* by libmediandk.so. Checked on a device (Android 16, API 36) with
    # `readelf --dyn-syms /system/lib64/libjnigraphics.so` and a dlopen/dlsym probe: every
    # AImageDecoder_* entry point resolves there and none of them resolves in libandroid.so, which
    # is why libandroid.so is *not* linked -- nothing fastfetch calls comes from it. Keep the
    # provider library linked for the reason the NDK requires it: an undefined weak symbol resolves
    # to NULL rather than failing the load, and FF_ANDROID_API_AT_LEAST() reads the platform level,
    # not the symbol, so it would send the call straight through a NULL pointer on every device new
    # enough to pass the guard.
    #
    # camera_android.c is deliberately not in this list. The camera2 NDK is a *library* that starts at
    # API 24, and a weak reference weakens the symbol, never the library: DT_NEEDED would still name
    # libcamera2ndk.so, and a device below API 24 would fail to load fastfetch at all. The NDK's guide
    # is explicit that there is no such thing as a weak library reference, and that dlopen is the only
    # way to reach a library newer than minSdkVersion. Nothing here pins ANDROID_PLATFORM, so a build
    # aimed below 24 would need that; on the supported path -- Termux, which targets 24 -- the library
    # is always present and the plain call is correct. libjnigraphics itself is one of them and is
    # linked unconditionally above, so the encoder only needs its symbol weakened, not its library.
    set_source_files_properties(
        ${CMAKE_CURRENT_SOURCE_DIR}/src/logo/image/aid.c
        ${CMAKE_CURRENT_SOURCE_DIR}/src/detection/media/media_android.c
        ${CMAKE_CURRENT_SOURCE_DIR}/src/detection/codec/codec_android.c
        PROPERTIES COMPILE_OPTIONS "-D__ANDROID_UNAVAILABLE_SYMBOLS_ARE_WEAK__;-Werror=unguarded-availability")
elseif(OHOS)
    target_link_libraries(libfastfetch
        PRIVATE "m"
        PRIVATE "native_display_manager"
        PRIVATE "wifi_ndk"
        PRIVATE "ohbattery_info"
        PRIVATE "ohcamera"
        PRIVATE "ohaudio"
        PRIVATE "deviceinfo_ndk.z"
        PRIVATE "ohinput"
        PRIVATE "ohgame_controller.z"
    )
elseif(Haiku)
    target_link_libraries(libfastfetch
        PRIVATE "network"
        PRIVATE "bnetapi"
        PRIVATE "media"
        PRIVATE "device"
        PRIVATE "bluetooth"
        PRIVATE "GL"
        PRIVATE "be"
        PRIVATE "gnu"
        PRIVATE "bsd"
    )
endif()

target_include_directories(libfastfetch
    PUBLIC ${PROJECT_BINARY_DIR}
    PUBLIC ${PROJECT_SOURCE_DIR}/src
)

if(ENABLE_SIXEL)
    # src/3rdparty/sixel/*.c include <sixel.h> (angle brackets, so the directory itself
    # has to be on the include path)
    target_include_directories(libfastfetch PRIVATE ${PROJECT_SOURCE_DIR}/src/3rdparty/sixel)

    # The vendored subset is not a library to be detected, so FF_HAVE_SIXEL can't come
    # from ff_lib_enable() and has to be defined here
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_SIXEL=1)
endif()

target_link_libraries(libfastfetch
    PRIVATE ${CMAKE_DL_LIBS}
)

target_compile_options(libfastfetch PUBLIC
    $<$<COMPILE_LANGUAGE:CXX>:-fno-exceptions -fno-rtti>)

if(FreeBSD)
    set(CMAKE_REQUIRED_INCLUDES "/usr/local/include" "/usr/include")
endif()
if(LINUX OR FreeBSD OR OpenBSD OR NetBSD OR OHOS)
    CHECK_INCLUDE_FILE("linux/videodev2.h" HAVE_LINUX_VIDEODEV2)
    if(HAVE_LINUX_VIDEODEV2)
        target_compile_definitions(libfastfetch PUBLIC FF_HAVE_LINUX_VIDEODEV2=1)
    endif()
endif()
if(NOT WIN32)
    if(OHOS)
        # The NDK ships <utmpx.h> with the struct only; getutxent() and friends live in <utmp.h>
        set(HAVE_UTMPX OFF)
    else()
        CHECK_INCLUDE_FILE("utmpx.h" HAVE_UTMPX)
    endif()
    if(HAVE_UTMPX)
        target_compile_definitions(libfastfetch PUBLIC FF_HAVE_UTMPX=1)
    endif()
    if(ENABLE_WORDEXP)
        # The symbol rather than the header, for the same reason as glob() below: the iOS and tvOS
        # SDKs ship <wordexp.h> but mark wordexp() unavailable on both platforms.
        #
        # check_symbol_exists() links a test program. On Android wordexp() lives in a separate
        # library (libandroid-wordexp), so the check has to link it as well. Without it the check
        # fails even though the header exists and the final binary links the library, and a build
        # targeting an API level without glob() (Termux uses API 24) ends up with neither backend.
        set(_FF_WORDEXP_REQUIRED_LIBRARIES "${CMAKE_REQUIRED_LIBRARIES}")
        if(FF_WORDEXP_LIBRARY)
            set(CMAKE_REQUIRED_LIBRARIES ${CMAKE_REQUIRED_LIBRARIES} ${FF_WORDEXP_LIBRARY})
        endif()
        check_symbol_exists("wordexp" "wordexp.h" HAVE_WORDEXP)
        set(CMAKE_REQUIRED_LIBRARIES "${_FF_WORDEXP_REQUIRED_LIBRARIES}")
        if(HAVE_WORDEXP)
            target_compile_definitions(libfastfetch PUBLIC FF_HAVE_WORDEXP=1)
            message(STATUS "wordexp.h found, wordexp support enabled")
        else()
            set(ENABLE_WORDEXP OFF)
        endif()
    endif()
    # bionic declares glob() and globfree() only from API 28, so check the symbol rather than
    # just the header. Other callers need glob even when wordexp is enabled.
    check_symbol_exists("glob" "glob.h" HAVE_GLOB)
    if(HAVE_GLOB)
        target_compile_definitions(libfastfetch PUBLIC FF_HAVE_GLOB=1)
    endif()
    if(NOT ENABLE_WORDEXP)
        if(HAVE_GLOB)
            message(STATUS "wordexp.h not found or disabled, glob used instead")
        else()
            message(STATUS "neither wordexp.h nor glob.h is usable, config paths will not be expanded")
        endif()
    endif()
    if(ENABLE_THREADS AND CMAKE_USE_PTHREADS_INIT)
        CHECK_INCLUDE_FILE("pthread_np.h" HAVE_PTHREAD_NP)
        if(HAVE_PTHREAD_NP)
            target_compile_definitions(libfastfetch PUBLIC FF_HAVE_PTHREAD_NP=1)
        endif()
    endif()
elseif(HAVE_WINRT)
    target_compile_definitions(libfastfetch PUBLIC FF_HAVE_WINRT=1)
endif()

set(PACKAGES_DISABLE_LIST "")
foreach(package_manager ${PACKAGE_MANAGERS})
    if(PACKAGES_DISABLE_${package_manager})
        list(APPEND PACKAGES_DISABLE_LIST "${package_manager}")
    endif()
endforeach()
if("${PACKAGES_DISABLE_LIST}" STREQUAL "")
    set(PACKAGES_DISABLE_LIST "FF_PACKAGES_FLAG_NONE")
else()
    message(STATUS "Disabled package managers: ${PACKAGES_DISABLE_LIST}")
    list(TRANSFORM PACKAGES_DISABLE_LIST PREPEND "FF_PACKAGES_FLAG_")
    list(TRANSFORM PACKAGES_DISABLE_LIST APPEND "_BIT")
    list(JOIN PACKAGES_DISABLE_LIST " | " PACKAGES_DISABLE_LIST)
endif()
target_compile_definitions(libfastfetch PUBLIC "FF_PACKAGES_DISABLE_LIST=${PACKAGES_DISABLE_LIST}")
if(PACKAGES_REMOVE_DISABLED)
    target_compile_definitions(libfastfetch PUBLIC FF_PACKAGES_REMOVE_DISABLED=1)
endif()

######################
# Executable targets #
######################

add_executable(fastfetch
    src/fastfetch.c
)
target_compile_definitions(fastfetch
    PRIVATE FASTFETCH_TARGET_BINARY_NAME=fastfetch
)
target_link_libraries(fastfetch
    PRIVATE libfastfetch
)

# Prevent fastfetch from linking to libstdc++
set(CMAKE_CXX_IMPLICIT_LINK_LIBRARIES "")
set(CMAKE_CXX_IMPLICIT_LINK_DIRECTORIES "")
set_target_properties(fastfetch PROPERTIES LINKER_LANGUAGE C)

if(WIN32)
    # version.rc embeds manifest.xml (RT_MANIFEST) and logo.ico (ICON) as *resource
    # references*, not as #includes, so the resource compiler never reports them and
    # CMake would keep a stale .res when only the manifest or the icon changes. Both
    # are plain files rather than generated ones, so declare them by hand; the source
    # file property is per-path, which is why flashfetch below needs no repeat.
    set_property(SOURCE src/common/windows/version.rc APPEND PROPERTY OBJECT_DEPENDS
        "${CMAKE_CURRENT_SOURCE_DIR}/src/common/windows/manifest.xml"
        "${CMAKE_CURRENT_SOURCE_DIR}/src/common/windows/logo.ico"
    )
    set_property(SOURCE src/3rdparty/pawnio/pawnio.rc APPEND PROPERTY OBJECT_DEPENDS
        "${CMAKE_CURRENT_SOURCE_DIR}/src/3rdparty/pawnio/IntelMSR.bin"
    )
    target_sources(fastfetch
        PRIVATE src/common/windows/version.rc
        PRIVATE src/3rdparty/pawnio/pawnio.rc
    )
elseif(APPLE)
    target_link_options(fastfetch
        PRIVATE LINKER:-sectcreate,__TEXT,__info_plist,Info.plist
    )
    # `LINKER:` options are handed to ld verbatim and are not registered as build
    # dependencies, so without this ninja never relinks when Info.plist changes.
    set_property(TARGET fastfetch APPEND PROPERTY LINK_DEPENDS "${CMAKE_CURRENT_BINARY_DIR}/Info.plist")
    fastfetch_apple_sign(fastfetch "${FASTFETCH_BUNDLE_ID}")
endif()

if(BINARY_LINK_TYPE STREQUAL "static")
    target_link_options(fastfetch PRIVATE "-static")
endif()

# Apply all above parameters to flashfetch if it is built
if (BUILD_FLASHFETCH)
    add_executable(flashfetch
        src/flashfetch.c
    )
    target_compile_definitions(flashfetch
        PRIVATE FASTFETCH_TARGET_BINARY_NAME=flashfetch
    )
    target_link_libraries(flashfetch
        PRIVATE libfastfetch
    )

    set_target_properties(flashfetch PROPERTIES LINKER_LANGUAGE C)

    if(WIN32)
        target_sources(flashfetch
            PRIVATE src/common/windows/version.rc
            PRIVATE src/3rdparty/pawnio/pawnio.rc
        )
    elseif(APPLE)
        # flashfetch embeds its own plist so that its CFBundleIdentifier matches the
        # identifier it is signed with below (see the APPLE block near the top).
        target_link_options(flashfetch
            PRIVATE LINKER:-sectcreate,__TEXT,__info_plist,Info.plist.flashfetch
        )
        set_property(TARGET flashfetch APPEND PROPERTY LINK_DEPENDS "${CMAKE_CURRENT_BINARY_DIR}/Info.plist.flashfetch")
        fastfetch_apple_sign(flashfetch "${FLASHFETCH_BUNDLE_ID}")
    endif()

    if(BINARY_LINK_TYPE STREQUAL "static")
        target_link_options(flashfetch PRIVATE "-static")
    endif()
endif()

###################
# Testing targets #
###################

if (BUILD_TESTS)
    add_executable(fastfetch-test-cache
        tests/cache.c
    )
    target_link_libraries(fastfetch-test-cache
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-logo
        tests/logo.c
    )
    target_link_libraries(fastfetch-test-logo
        PRIVATE libfastfetch
    )

    if (WIN32)
        add_executable(fastfetch-test-glob
            tests/glob.c
        )
        target_link_libraries(fastfetch-test-glob
            PRIVATE libfastfetch
        )
    endif()

    add_executable(fastfetch-test-spin
        tests/spin.c
    )
    target_link_libraries(fastfetch-test-spin
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-strbuf
        tests/strbuf.c
    )
    target_link_libraries(fastfetch-test-strbuf
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-list
        tests/list.c
    )
    target_link_libraries(fastfetch-test-list
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-format
        tests/format.c
    )
    target_link_libraries(fastfetch-test-format
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-color
        tests/color.c
    )
    target_link_libraries(fastfetch-test-color
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-duration
        tests/duration.c
    )
    target_link_libraries(fastfetch-test-duration
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-time
        tests/time.c
    )
    target_link_libraries(fastfetch-test-time
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-strutil
        tests/strutil.c
    )
    target_link_libraries(fastfetch-test-strutil
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-networking
        tests/networking.c
    )
    target_link_libraries(fastfetch-test-networking
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-base64
        tests/base64.c
    )
    target_link_libraries(fastfetch-test-base64
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-parsing
        tests/parsing.c
    )
    target_link_libraries(fastfetch-test-parsing
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-properties
        tests/properties.c
    )
    target_link_libraries(fastfetch-test-properties
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-size
        tests/size.c
    )
    target_link_libraries(fastfetch-test-size
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-font
        tests/font.c
    )
    target_link_libraries(fastfetch-test-font
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-frequency
        tests/frequency.c
    )
    target_link_libraries(fastfetch-test-frequency
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-percent
        tests/percent.c
    )
    target_link_libraries(fastfetch-test-percent
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-temps
        tests/temps.c
    )
    target_link_libraries(fastfetch-test-temps
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-endian
        tests/endian.c
    )
    target_link_libraries(fastfetch-test-endian
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-endian-bigendian
        tests/endian-bigendian.c
    )
    target_link_libraries(fastfetch-test-endian-bigendian
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-gpu-pci
        tests/gpu_pci.c
    )
    target_link_libraries(fastfetch-test-gpu-pci
        PRIVATE libfastfetch
    )

    add_executable(fastfetch-test-edid
        tests/edid.c
    )
    target_link_libraries(fastfetch-test-edid
        PRIVATE libfastfetch
    )
    if (NOT WIN32)
        add_executable(fastfetch-test-path tests/path.c)
        target_link_libraries(fastfetch-test-path PRIVATE libfastfetch)
    endif()

    enable_testing()
    add_test(NAME test-cache COMMAND fastfetch-test-cache)
    add_test(NAME test-logo COMMAND fastfetch-test-logo)
    if (WIN32)
        add_test(NAME test-glob COMMAND fastfetch-test-glob)
    endif()
    add_test(NAME test-spin COMMAND fastfetch-test-spin)
    add_test(NAME test-strbuf COMMAND fastfetch-test-strbuf)
    add_test(NAME test-list COMMAND fastfetch-test-list)
    add_test(NAME test-format COMMAND fastfetch-test-format)
    add_test(NAME test-color COMMAND fastfetch-test-color)
    add_test(NAME test-duration COMMAND fastfetch-test-duration)
    add_test(NAME test-time COMMAND fastfetch-test-time)
    add_test(NAME test-strutil COMMAND fastfetch-test-strutil)
    add_test(NAME test-networking COMMAND fastfetch-test-networking)
    add_test(NAME test-base64 COMMAND fastfetch-test-base64)
    add_test(NAME test-parsing COMMAND fastfetch-test-parsing)
    add_test(NAME test-properties COMMAND fastfetch-test-properties)
    add_test(NAME test-size COMMAND fastfetch-test-size)
    add_test(NAME test-font COMMAND fastfetch-test-font)
    add_test(NAME test-frequency COMMAND fastfetch-test-frequency)
    add_test(NAME test-percent COMMAND fastfetch-test-percent)
    add_test(NAME test-temps COMMAND fastfetch-test-temps)
    add_test(NAME test-endian COMMAND fastfetch-test-endian)
    add_test(NAME test-endian-bigendian COMMAND fastfetch-test-endian-bigendian)
    add_test(NAME test-gpu-pci COMMAND fastfetch-test-gpu-pci)
    add_test(NAME test-edid COMMAND fastfetch-test-edid)
    # A regression in the EDID parser can turn the scan into an infinite loop.
    set_tests_properties(test-edid PROPERTIES TIMEOUT 30)
    if (NOT WIN32)
        add_test(NAME test-path COMMAND fastfetch-test-path)
    endif()
endif()

##################
# install target #
##################

include(GNUInstallDirs)

install(
    TARGETS fastfetch
    DESTINATION "${CMAKE_INSTALL_BINDIR}"
)

if (TARGET flashfetch)
    install(
        TARGETS flashfetch
        DESTINATION "${CMAKE_INSTALL_BINDIR}"
    )
endif()

install(
    FILES "${CMAKE_SOURCE_DIR}/completions/${CMAKE_PROJECT_NAME}.bash"
    DESTINATION "${CMAKE_INSTALL_DATAROOTDIR}/bash-completion/completions"
    RENAME "${CMAKE_PROJECT_NAME}"
)

install(
    FILES "${CMAKE_SOURCE_DIR}/completions/${CMAKE_PROJECT_NAME}.zsh"
    DESTINATION "${CMAKE_INSTALL_DATAROOTDIR}/zsh/site-functions"
    RENAME "_${CMAKE_PROJECT_NAME}"
)

install(
    FILES "${CMAKE_SOURCE_DIR}/completions/${CMAKE_PROJECT_NAME}.fish"
    DESTINATION "${CMAKE_INSTALL_DATAROOTDIR}/fish/vendor_completions.d"
    RENAME "${CMAKE_PROJECT_NAME}.fish"
)

install(
    DIRECTORY "${CMAKE_SOURCE_DIR}/presets"
    DESTINATION "${CMAKE_INSTALL_DATAROOTDIR}/${CMAKE_PROJECT_NAME}"
)

if(INSTALL_LICENSE)
    install(
        FILES "${CMAKE_SOURCE_DIR}/LICENSE"
        DESTINATION "${CMAKE_INSTALL_DATAROOTDIR}/licenses/${CMAKE_PROJECT_NAME}"
    )
endif()

install(
    FILES "${PROJECT_BINARY_DIR}/fastfetch.1"
    DESTINATION "${CMAKE_INSTALL_MANDIR}/man1"
)

##################
# package target #
##################

set(CPACK_GENERATOR "TGZ;ZIP")
if(APPLE)
    if(CMAKE_OSX_ARCHITECTURES MATCHES ";") # multiple architectures, e.g. arm64;x86_64
        set(_FF_CPACK_ARCH universal)
    elseif(CMAKE_SYSTEM_PROCESSOR)
        set(_FF_CPACK_ARCH ${CMAKE_SYSTEM_PROCESSOR})
    elseif(CMAKE_OSX_ARCHITECTURES STREQUAL "arm64")
        # CMAKE_SYSTEM_PROCESSOR is empty when cross-compiling for iOS / tvOS
        set(_FF_CPACK_ARCH aarch64)
    elseif(CMAKE_OSX_ARCHITECTURES STREQUAL "x86_64")
        set(_FF_CPACK_ARCH amd64)
    else()
        set(_FF_CPACK_ARCH ${CMAKE_OSX_ARCHITECTURES})
    endif()
    if(tvOS)
        string(TOLOWER "${CMAKE_PROJECT_NAME}-tvos-${_FF_CPACK_ARCH}" CPACK_PACKAGE_FILE_NAME)
    elseif(iOS)
        string(TOLOWER "${CMAKE_PROJECT_NAME}-ios-${_FF_CPACK_ARCH}" CPACK_PACKAGE_FILE_NAME)
    else()
        string(TOLOWER "${CMAKE_PROJECT_NAME}-macos-${_FF_CPACK_ARCH}" CPACK_PACKAGE_FILE_NAME) # use macos instead of darwin
    endif()
elseif(OHOS)
    # OHOS forces IS_MUSL on, so it has to be tested before IS_MUSL, or the package would be
    # named like the musl Linux build.
    string(TOLOWER "${CMAKE_PROJECT_NAME}-ohos-${CMAKE_SYSTEM_PROCESSOR}" CPACK_PACKAGE_FILE_NAME)
elseif(IS_MUSL)
    string(TOLOWER "${CMAKE_PROJECT_NAME}-musl-${CMAKE_SYSTEM_PROCESSOR}" CPACK_PACKAGE_FILE_NAME)
else()
    string(TOLOWER "${CMAKE_PROJECT_NAME}-${CMAKE_SYSTEM_NAME}-${CMAKE_SYSTEM_PROCESSOR}" CPACK_PACKAGE_FILE_NAME)
endif()

if(LINUX)
    find_program(HAVE_DPKG "dpkg")
    if(HAVE_DPKG)
        set(CPACK_GENERATOR "${CPACK_GENERATOR};DEB")

        set(CPACK_DEBIAN_PACKAGE_SECTION "utils")
        set(CPACK_DEBIAN_PACKAGE_PRIORITY "optional")

        if(NOT IS_MUSL)
            EXECUTE_PROCESS(
                COMMAND getconf GNU_LIBC_VERSION
                OUTPUT_VARIABLE GLIBC_VERSION
                OUTPUT_STRIP_TRAILING_WHITESPACE)
            if(GLIBC_VERSION)
                STRING(REPLACE "glibc " "" GLIBC_VERSION ${GLIBC_VERSION})
                set(CPACK_DEBIAN_PACKAGE_DEPENDS "libc6 (>= ${GLIBC_VERSION})")
                message(STATUS "found glibc ${GLIBC_VERSION}")
            else()
                message(WARNING "Could not determine glibc version. If `musl` is used, `-DIS_MUSL=ON` should be set")
            endif()
        endif()
    endif()

    if(NOT IS_MUSL)
        find_program(HAVE_RPMBUILD "rpmbuild")
        if(HAVE_RPMBUILD)
            set(CPACK_GENERATOR "${CPACK_GENERATOR};RPM")

            set(CPACK_RPM_PACKAGE_LICENSE "MIT")
        endif()
    endif()
elseif(FreeBSD AND NOT DragonFly)
    set(CPACK_FREEBSD_PACKAGE_LICENSE "MIT")
    set(CPACK_GENERATOR "${CPACK_GENERATOR};FREEBSD")
elseif(iOS AND NOT tvOS AND TARGET_DIR_ROOT STREQUAL "/var/jb")
    # Rootless jailbreak package. CMAKE_INSTALL_PREFIX already points at /var/jb/usr, so the
    # staged tree has the var/jb prefix dpkg expects; only the Debian architecture has to be
    # supplied because dpkg on the device uses iphoneos-arm64 and the host dpkg (if any) does not.
    set(CPACK_GENERATOR "${CPACK_GENERATOR};DEB")
    set(CPACK_DEBIAN_PACKAGE_ARCHITECTURE "iphoneos-arm64")
    set(CPACK_DEBIAN_FILE_NAME "DEB-DEFAULT")
    set(CPACK_DEBIAN_PACKAGE_SECTION "utils")
    set(CPACK_DEBIAN_PACKAGE_PRIORITY "optional")
endif()

set(CPACK_SET_DESTDIR ON)

set(CPACK_PACKAGE_CONTACT "Carter Li <zhangsongcui@live.cn>")
set(CPACK_PACKAGE_DESCRIPTION "\
fastfetch is a neofetch-like tool for fetching system information and displaying them in a pretty way. \
It is written mostly in C to achieve much better performance.\
")

include(CPack)
