# 从 C 迁移到 C++ 的方案

本文是迁移设计，不表示迁移已经完成。示例是接口和关键调用的示意，省略了与迁移无关的现有实现；不能直接复制为完整模块。

## 目标与边界

- 项目自有的 C 源文件迁到 GNU C++17，Windows 构建统一使用 C++20；Objective-C 源文件迁到 Objective-C++17。保留现有 C++ 源文件的目标语言版本：目前 Windows 为 C++20，Haiku 为 C++17。跨平台代码仍需兼容 C++17。
- 只要求 GCC 和 Clang，不以 MSVC 为目标。允许有必要的 GNU 扩展，但要在相关 GCC、Clang 及其目标平台上验证；不把 C++20 的指定初始化当作 C++17 使用。
- 项目 C++ 和 Objective-C++ 单元关闭 RTTI、异常；最终可执行文件不直接链接 C++ 标准库或 C++ ABI 运行库。这里不禁止 C 标准库、Objective-C 运行时及现有系统库，也不禁止不会产生库依赖的标准头文件设施。
- 保持命令行、配置、模块发现、检测语义及输出兼容；性能、二进制大小和可选依赖不能未经测量就假定不变。
- 第三方源码（例如 `src/3rdparty/yyjson`、`src/3rdparty/sixel`）继续作为 C 编译，并通过其 C 接口调用，避免维护无关的上游分叉。若“全部源码必须编译为 C++”也包括第三方，需另行评估及修改本边界。

M0 基线中 CMake 项目以 C23 为主，仅在 Windows、Haiku 启用 C++；现有 Windows C++ 源文件依赖 C++20。`fastfetch` 和 `flashfetch` 已尝试使用 C 链接器避免链接 `libstdc++`，这不是所有新目标和平台自动满足约束的证明。

## 分层和依赖方向

```text
入口 / 配置 / 调度
    ↓ 查询注册表、构造具体 options、调用基类接口
module 层：配置解析、输出、JSON、模块元数据
    ↓ 检测请求和结果
detection 层：平台检测、结果和错误，不负责展示
    ↓
common 层：FFlist<T>、FFstrbuf、资源工具、option 基类等
    ↓
系统 API / 第三方 C 接口
```

目前部分检测头文件引用 `modules/.../option.h`，例如 CPU。这是已有反向依赖，不能仅改文件扩展名解决。迁移时逐个把检测所需字段提取为 detection 层的请求类型，或将相关数据类型移至无模块依赖的共享头；module 负责转换。先保留原字段含义和默认值，不把打印、配置解析移进 detection。

以下以 Camera 贯穿三层：迁移前入口位于 `src/modules/camera/camera.c`，当前入口为 `src/modules/camera/camera.cpp`，检测接口位于 `src/detection/camera/camera.h`，新旧列表接口分别位于 `src/common/FFlist.hpp` 和 `src/common/FFlist.h`。Camera 没有检测专用选项，避免引入不必要的请求类型。CPU 有检测专用选项，后文另给示例。

## common 层：类型化列表

### 接口示例

以下是**过渡阶段**的接口：先保留显式初始化和销毁，避免一次性改变所有元素的所有权语义。后续 RAII 方案及其独立里程碑见“实施节点与里程碑”；完成 RAII 后，这些接口和 Camera 手工清理示例需要随之调整。

```cpp
// common/FFlist.hpp：过渡接口示意，函数实现省略
namespace ff {
template<typename T>
struct FFlist {
    T* data;
    uint32_t length;
    uint32_t capacity;

    void init();
    void destroy();
    bool reserve(uint32_t capacity);
    T* add(); // 失败返回 nullptr
    T* get(uint32_t index);
    const T* get(uint32_t index) const;
};
}
```

调用方从 `FF_LIST_ADD(FFCameraResult, result)` 改成 `result.add()`；列表元素类型由 `ff::FFlist<FFCameraResult>` 确定。`shift`、`pop`、`insertAt`、`removeAt`、`contains`、`sort` 等也提供类型安全成员函数，不再接收 `elementSize` 或强制转换回调函数指针。排序必须使用签名正确的适配器或类型化排序实现，不能调用经错误函数指针转换的比较器。

### 存储及所有权契约

1. 首阶段只支持经编译期检查的平凡默认构造、平凡复制、平凡析构且不超出所选分配器对齐能力的元素。逐一审计现有元素类型；不能为了通过断言而强转，也不能把有非平凡析构或移动操作的对象塞进此实现。
2. C++17 中 `malloc`/`realloc` 本身不能作为创建任意 `T` 对象的依据。扩容应分配新存储、按 C++17 规则开始元素生命周期，再迁移平凡元素并释放旧存储；实现必须明确数组对象、对齐和生命周期，不直接照搬当前字节缓冲区实现。避免假定 C++20 的隐式生命周期规则适用于 C++17。
3. 容量乘法和增长先检查溢出；分配失败时保留原列表，`reserve` 返回 `false`、`add` 返回空指针，调用方必须传播错误或明确报错，不能返回成功形态。其他操作也要明确失败契约。
4. `destroy()` 只释放列表存储，不自动销毁元素持有的 `FFstrbuf`、句柄或嵌套列表；调用者仍按各结果类型现有契约先清理元素。`clear`、删除、移动和失败路径同样要明确谁负责内部资源。
5. 此阶段列表是可平凡复制的手工所有权类型，**禁止把普通复制当作所有权复制**。提供显式的 move/take 操作并清空源；审计已有结构体复制、`memcpy`、容器嵌套和返回值。不要同时引入会与手工销毁重复执行的容器析构函数。
6. 增长会使指针失效；空列表遍历不能对空指针做减法。现有 `ffListGet` 检查 `capacity` 而不是 `length`，先审计实际调用；如果改为只允许访问已添加元素，必须同时迁移依赖预留槽的调用，不能静默改变行为。

例如，Camera 的调用者需要在错误和成功路径都释放已加入的结果：

```cpp
// module 层中的局部作用域守卫示意
struct CameraResultsGuard {
    ff::FFlist<FFCameraResult>& list;
    ~CameraResultsGuard() {
        for (uint32_t i = 0; i < list.length; ++i) {
            FFCameraResult* camera = list.get(i);
            ffStrbufDestroy(&camera->name);
            ffStrbufDestroy(&camera->vendor);
            ffStrbufDestroy(&camera->id);
            ffStrbufDestroy(&camera->colorspace);
        }
        list.destroy();
    }
};
```

这要求所有平台在结果计入 `length` 后立即初始化上述字段，且即使后续检测失败也满足清理契约。现有代码中成功后清理的循环要迁移到共同清理路径；检测错误时若已有部分结果也要清理。上述守卫本身不能复制或被多次使用；实际实现应显式禁止复制。

`common/argType.h` 的 `_Generic` 和 `common/impl/format.c` 的无类型列表转换也必须同步迁移。当前 `FF_ARG_TYPE_LIST` 的实现实际上按 `FFstrbuf` 列表处理：用重载或模板只接受 `ff::FFlist<FFstrbuf>`，格式化及 Lua 分支读取相同的确切类型，不要把任意 `ff::FFlist<T>` 当作布局相同的另一实例。

## detection 层：类型化结果，不混入展示逻辑

### Camera 示例

保留现有平台分发与错误字符串约定，修改所有平台和 `nosupport` 实现，而不只修改 Linux：

```cpp
// 当前接口：声明具有 C 链接名，但其参数是 C++ 类型，仅供 C++ 调用。
extern "C" const char* ffDetectCamera(ff::FFlist<FFCameraResult>* result);
```

```cpp
// detection/camera/camera_linux.cpp：发现设备后的片段
FFCameraResult* camera = result->add();
if (!camera)
    return "Failed to allocate camera result";

ffStrbufInitS(&camera->name, reinterpret_cast<const char*>(cap.card));
ffStrbufInit(&camera->vendor);
ffStrbufInitS(&camera->id, reinterpret_cast<const char*>(cap.bus_info));
ffStrbufInit(&camera->colorspace);
camera->width = fmt.fmt.pix.width;
camera->height = fmt.fmt.pix.height;
// 保留原 colorspace 映射和平台检测逻辑。
```

`camera_windows.cpp` 保持 C++20，`camera_apple.m` 已改为 `.mm` 并保留原 ARC、weak import 和系统版本判断，Apple 平台尚未验证。当前 `ffDetectCamera` 的声明和定义保留 `extern "C"` 链接名，以兼容现有 Windows 链接器测试桩；其参数是 C++ 模板类型，**不因此成为可供 C 源代码调用的 C ABI**。模板头不能放在 `extern "C"` 块中。若以后有真正的 C 调用者，需提供使用 C 类型的独立包装；最终内部接口的链接方式可随调度迁移再统一。

### 带检测参数的模块：CPU

CPU 的 detection 现在直接依赖 `FFCPUOptions`。可以在 detection 头中定义仅含检测需要的字段的 `FFCPUDetectOptions`，模块转换后传入：

```cpp
// detection/cpu/cpu.h：字段必须依据所有平台实现审计后确定
struct FFCPUDetectOptions {
    bool temp;
    const FFstrbuf* tempSensor; // 借用；调用期间由模块持有
};
const char* ffDetectCPU(const FFCPUDetectOptions& options, FFCPUResult& result);

// module/cpu 中调用的示意，其他字段以审计结果为准
FFCPUDetectOptions request{options.temp, &options.tempSensor};
const char* error = ffDetectCPU(request, cpu);
```

要检查所有 CPU 平台和公共检测函数访问的选项，不能假设示例中两个字段已经覆盖完整需求；借用指针不得跨越 options 生命周期。其他模块同理，prepare/检测两阶段必须使用等价的配置快照。

## module 层：继承和运行时调度

### 元数据与选项对象

当前 `FFModuleBaseInfo` 同时包含静态元数据和接收 `void*` 的回调，模块通过不兼容的函数指针转换调用。建议保留独立的模块元数据/注册表，运行时行为放到选项基类。以下是核心形状，原名称、翻译、格式参数、默认顺序等字段仍须保留：

当前过渡实现已在 `common/option.hpp` 增加 `FFModuleOptions` 和固定存储构造/销毁辅助函数，并用 Codec、Camera 和 DiskIO 验证继承式派发。C 调度器仍通过原回调接收存储地址，`FFModuleOptionCallbacks<T>` 的准确签名适配器先恢复具体对象，再转换为基类指针；`FFCodecOptions` 和 `FFDiskIOOptions` 暂时作为派生类成员供旧 C 检测接口使用。DiskIO 使用默认空实现的虚 `prepare()`，由旧调度路径构造和解析选项后通过专用桥接调用。下方元数据拆分和直接使用基类指针的调度仍是后续目标。

```cpp
// common/option.h：接口示意
struct FFModuleOptions {
    virtual void prepare() {} // 无准备阶段时保持原有不执行行为
    virtual void parseJsonObject(yyjson_val* module) = 0;
    virtual bool printModule() = 0;
    virtual bool generateJsonResult(yyjson_mut_doc* doc, yyjson_mut_val* module) = 0;
    virtual void generateJsonConfig(yyjson_mut_doc* doc, yyjson_mut_val* module) = 0;

protected:
    ~FFModuleOptions() = default; // 不通过基类指针 delete
};

struct FFModuleBaseInfo {
    // 原有元数据字段，此处省略
    bool hasJsonResult;
    bool hasJsonConfig;
    FFModuleOptions* (*construct)(void* storage);
    void (*destroy)(FFModuleOptions* options);
};
```

`hasJsonResult`、`hasJsonConfig` 保留原来回调可为空的差异：调度器检查标记，再决定调用还是输出原有 `Unsupported for JSON format` 等结果；没有配置生成器时不生成配置字段。每个派生类都实现接口，不能用静默成功的默认实现掩盖不支持的操作。

### Camera 示例

```cpp
// 目标设计示意；当前 CameraModuleOptions 持有旧 FFCameraOptions 成员。
struct FFCameraOptions final : FFModuleOptions {
    FFModuleArgs moduleArgs;

    FFCameraOptions();
    ~FFCameraOptions();
    void parseJsonObject(yyjson_val* module) override;
    bool printModule() override;
    bool generateJsonResult(yyjson_mut_doc* doc, yyjson_mut_val* module) override;
    void generateJsonConfig(yyjson_mut_doc* doc, yyjson_mut_val* module) override;
};

// modules/camera/camera.cpp
FFCameraOptions::FFCameraOptions() {
    ffOptionInitModuleArg(&moduleArgs, "󰄀");
}
FFCameraOptions::~FFCameraOptions() {
    ffOptionDestroyModuleArg(&moduleArgs);
}

bool FFCameraOptions::printModule() {
    ff::FFlist<FFCameraResult> result;
    result.init();
    CameraResultsGuard cleanup{result};
    const char* error = ffDetectCamera(&result);
    if (error) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Camera), 0, &moduleArgs,
                     FF_PRINT_TYPE_DEFAULT, "%s", error);
        return false;
    }
    if (result.length == 0) {
        ffPrintError(FF_MODULE_GET_DISPLAY_NAME(Camera), 0, &moduleArgs,
                     FF_PRINT_TYPE_DEFAULT, "No camera found");
        return false;
    }
    for (uint32_t i = 0; i < result.length; ++i) {
        uint8_t index = static_cast<uint8_t>(result.length == 1 ? 0 : i + 1);
        printDevice(this, result.get(i), index);
    }
    return true;
}
```

JSON 解析、结果生成和配置生成分别迁移原函数，保留字段名、空结果和错误行为；JSON 结果也使用同样的结果清理契约。示例中的 `printDevice` 沿用现有模块辅助函数。

### 构造、析构和调度

现有 `commandoption.c`、`jsonconfig.c` 使用固定大小的栈缓冲区。可继续使用，但必须真正构造对象、正确对齐，并通过构造返回的基类指针进行虚调用：

```cpp
// common/option.h：注册辅助函数示意；需要 <new>、<cstddef>
constexpr size_t FF_OPTION_ALIGNMENT = alignof(max_align_t);

template<typename T>
FFModuleOptions* ffConstructOptions(void* storage) {
    static_assert(sizeof(T) <= FF_OPTION_MAX_SIZE);
    static_assert(alignof(T) <= FF_OPTION_ALIGNMENT);
    return ::new (storage) T();
}

template<typename T>
void ffDestroyOptions(FFModuleOptions* options) {
    static_cast<T*>(options)->~T();
}
```

每个模块的注册项绑定 `ffConstructOptions<FFCameraOptions>` 和 `ffDestroyOptions<FFCameraOptions>` 等正确类型的函数；不能用 `void*` 转换函数指针。调度处以 `alignas(FF_OPTION_ALIGNMENT) unsigned char storage[FF_OPTION_MAX_SIZE]` 存储，使用构造函数返回的指针，作用域守卫持有该指针及对应注册项的销毁函数，确保每条正常返回路径恰好销毁一次。不要假定基类子对象与缓冲区起始地址相同，也不要通过基类指针 `delete`。当前过渡实现仍受旧 C 调度器 `alignas(uint64_t)` 限制，并在编译期拒绝更大或过度对齐的选项；上例的 `max_align_t` 是后续同步修改存储与调用方时的目标，不是当前承诺。

构造函数不抛异常；资源初始化失败必须使用明确的错误约定，不能产生表面成功的对象。对于纯虚函数及编译器可能生成的 ABI 符号，要检查各平台实际产物；如需 `__cxa_pure_virtual`，提供统一、明确终止的实现并与现有 Windows 实现去重，而不是通过链接 C++ ABI 库掩盖依赖。`FF_OPTION_MAX_SIZE` 和对齐要求以所有平台具体类型的编译期检查为准，不能只在当前平台测量。

同时迁移：

- `modules/modules.c` 的按首字母注册表、禁用模块宏，以及帮助、翻译名、格式参数和默认排序读取。
- `commandoption.c` 与 `jsonconfig.c` 的配置解析、普通打印、JSON 结果、完整配置生成和未知模块路径。
- DiskIO、NetIO、PublicIP、Top、Weather 等 prepare 分支中的具体类型构造和析构；保留 prepare 与实际检测的一致配置。CPUUsage、Command 也保留各自现有特殊行为。
- 所有 `sizeof(FF...Options)` 检查和选项对象的直接调用点，包括继承带来的对象大小及对齐变化。

## `_Generic` 迁移

目前项目自有 C/Objective-C 源码中的 `_Generic` 集中在两个头文件：`common/argType.h` 的 `FF_ARG` 和 `common/endian.h` 的字节序读取宏。第三方 C 源码仍按 C 编译，不需要为了本项目的 C++ 迁移改写。迁移时重新搜索所有源文件及生成代码，防止清单过时。

### `FF_ARG`：类型映射与借用值

`FF_ARG` 不能只替换为一个返回 `FFformatarg` 的函数：它同时用于格式化参数和 Windows 注册表参数，前者的名字是 `const char*`，后者是 `const wchar_t*`；前者只读，后者会向目标值写入。建议共享类型映射，但分别提供 `ffFormatArg` 和 `ffRegArg`，并把调用点显式替换为对应函数。

目前 `common/format.hpp` 和 `common/windows/registry.hpp` 已提供标量、字符串缓冲区及二进制缓冲区的类型安全接口；格式化还接受字符指针和数组。它们拒绝不支持的类型和非字符串临时对象，注册表目标还必须可写。旧 C 调用继续使用 `FF_ARG`。格式化通过 `FFFormatListView` 借用 `ff::FFlist<FFstrbuf>`，为旧 C 消费者创建真正的 `FFlist` 视图，而不是将两种列表互相强转：

```cpp
const FFFormatListView view(strings);
const FFformatarg args[] = {ffFormatArg(view, "strings")};
// 在这里使用 args。
```

视图和其源列表及元素必须保持存活，且在使用参数前不能修改列表或元素；视图不拥有或释放存储。注册表的 `ffRegArg(strings, L"name")` 直接接受可写的 `ff::FFlist<FFstrbuf>` 左值，通过专用标签和 C++ 辅助函数处理 `REG_MULTI_SZ`。该值转换成功时销毁原有字符串并替换列表，转换失败时保持原列表不变；`ffRegReadValues` 若处理后续值失败，不会回滚之前已成功处理的值。调用者仍负责销毁新字符串及列表。旧 C 列表仍走原有分支，两者不会互相强转。下面的列表特化示例是最终统一接口的目标设计，并非当前过渡实现。

`ffRegSetCxxStringList` 是这个可写过渡桥接的实现入口：C 注册表读取器无法按旧 `FFlist` 类型访问 C++ 模板实例，因此先读取原始值，再由 C++ 函数转换并管理临时列表与元素，成功后提交替换。它不是最终统一列表 API；当注册表消费者和调用点完整迁到类型化 C++ 接口后可移除。

类型映射保持现有标签：`uint32_t`、`uint64_t`、`uint16_t`、`uint8_t`、`int32_t`、`bool`、`float`、`double`、`FFstrbuf` 和 `FFArgBuffer` 分别映射到原标签；`char*`、`const char*` 映射为 `FF_ARG_TYPE_STRING`；目标设计中列表只接受 `ff::FFlist<FFstrbuf>` 并映射为 `FF_ARG_TYPE_LIST`。过渡期格式化视图使用旧列表标签，注册表使用 `FF_ARG_TYPE_CXX_STRBUF_LIST` 区分目标对象。不支持的类型编译失败，不按大小猜类型，也不自动转换为其他整数类型。

下例展示核心形状；实际代码还须补全上表的全部特化，放在类型已完整定义的头文件中：

```cpp
#include <type_traits>

template<typename T> struct FFArgTraits; // 未支持的类型没有定义
template<> struct FFArgTraits<uint32_t> {
    static constexpr FFArgType type = FF_ARG_TYPE_UINT;
};
template<> struct FFArgTraits<FFstrbuf> {
    static constexpr FFArgType type = FF_ARG_TYPE_STRBUF;
};
template<> struct FFArgTraits<ff::FFlist<FFstrbuf>> {
    static constexpr FFArgType type = FF_ARG_TYPE_LIST;
};

// FFformatarg 和 FFArgType 沿用现有定义。
template<typename T>
FFformatarg ffFormatArg(T&& value, const char* name) {
    using Raw = std::remove_reference_t<T>;
    using Decayed = std::decay_t<T>;
    if constexpr (std::is_same_v<Decayed, char*> ||
                  std::is_same_v<Decayed, const char*>) {
        return {FF_ARG_TYPE_STRING, value, name};
    } else {
        static_assert(std::is_lvalue_reference_v<T&&>, "format value must be an lvalue");
        static_assert(!std::is_volatile_v<Raw>, "volatile format value is unsupported");
        using Value = std::remove_cv_t<Raw>;
        return {FFArgTraits<Value>::type, &value, name};
    }
}
```

字符串分支保存字符指针本身，而不是指针变量的地址；它也允许字符串字面量或返回字符指针的表达式。其他类型保存对象地址，只接受左值，以免保存临时数值或临时 `FFstrbuf` 的地址。函数实参只求值一次；借用的字符串、数值、列表和参数名必须存活到格式化消费结束。不要让这些指针跨异步任务或延迟执行；如有延迟消费，应另行定义拥有数据的类型。

例如，将原来传入 C 复合字面量数组的调用改为具名数组，保留格式参数顺序和名字：

```cpp
const FFformatarg args[] = {
    ffFormatArg(device->name, "name"),
    ffFormatArg(device->width, "width"),
};
ffPrintFormat(moduleName, index, &moduleArgs, FF_PRINT_TYPE_DEFAULT,
              static_cast<uint32_t>(sizeof(args) / sizeof(args[0])), args);
```

这里 `device`、`moduleName` 和 `moduleArgs` 表示现有 `printDevice` 调用上下文。同步迁移 `FF_PRINT_FORMAT_CHECKED` 等检查宏，避免把临时数组、多次求值或失效指针带入 C++。如需要表达式结果，先赋给生命周期足够长的具名变量。

C++ 模式下，`ARRAY_SIZE` 和上述检查宏使用类型化数组检查，拒绝指针；数组长度检查处于未求值上下文，实际参数表达式仍只求值一次。C 模式保留原有实现。

注册表路径另用可写目标，例如将 `FFRegValueArg::value` 从 `const void*` 调整为 `void*`，并同步修改其直接初始化和处理函数：

```cpp
// FFRegValueArg 的 name 保持 const wchar_t*，value 改为 void*。
template<typename T>
FFRegValueArg ffRegArg(T& value, const wchar_t* name) {
    static_assert(!std::is_const_v<T> && !std::is_volatile_v<T>,
                  "registry destination must be mutable");
    constexpr FFArgType type = FFArgTraits<T>::type;
    static_assert(type == FF_ARG_TYPE_UINT || type == FF_ARG_TYPE_UINT64 ||
                  type == FF_ARG_TYPE_UINT16 || type == FF_ARG_TYPE_UINT8 ||
                  type == FF_ARG_TYPE_BOOL || type == FF_ARG_TYPE_FLOAT ||
                  type == FF_ARG_TYPE_DOUBLE || type == FF_ARG_TYPE_STRBUF ||
                  type == FF_ARG_TYPE_LIST || type == FF_ARG_TYPE_BUFFER,
                  "unsupported registry destination");
    return {type, &value, name};
}

uint32_t ubr = 0;
const FFRegValueArg args[] = {ffRegArg(ubr, L"UBR")};
// 在 args 和 ubr 的生命周期内调用 ffRegReadValues。
```

这保留注册表实际支持的类型集合，拒绝 const 目标和临时对象；原来的 `FF_ARG_TYPE_INT`、字符串目标在注册表中本来就不支持。实际过渡实现为 `REG_MULTI_SZ` 增加了类型化列表专用分支，先构造临时结果再替换旧元素，旧 C 列表分支保持不变。迁移 `FFPlatform_windows`、CPU、字体、终端字体和 WMTheme 等所有注册表调用，不能只覆盖模块格式化。

### `FF_READ_LE` / `FF_READ_BE`：`constexpr` 类型化函数

字节序宏在转换分支用 `_Generic` 匹配 16/32/64 位无符号整数；同序分支当前只是 `(x)`。以按值模板保留窄类型和单次求值，并使用 `if constexpr` 选择 builtin。示例延续现有大小端判断：

```cpp
#include <stdint.h>
#include <type_traits>

template<typename T>
constexpr bool ffEndianType = std::is_same_v<T, uint16_t> ||
                              std::is_same_v<T, uint32_t> ||
                              std::is_same_v<T, uint64_t>;

template<typename T>
constexpr T ffByteSwap(T value) noexcept {
    static_assert(ffEndianType<T>, "expected uint16_t, uint32_t or uint64_t");
    if constexpr (std::is_same_v<T, uint16_t>)
        return __builtin_bswap16(value);
    else if constexpr (std::is_same_v<T, uint32_t>)
        return __builtin_bswap32(value);
    else
        return __builtin_bswap64(value);
}

template<typename T>
constexpr T ffReadLE(T value) noexcept {
    static_assert(ffEndianType<T>, "expected uint16_t, uint32_t or uint64_t");
#if (defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__) || \
    (defined(__BIG_ENDIAN__) && __BIG_ENDIAN__)
    return ffByteSwap(value);
#else
    return value;
#endif
}

template<typename T>
constexpr T ffReadBE(T value) noexcept {
    static_assert(ffEndianType<T>, "expected uint16_t, uint32_t or uint64_t");
#if (defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__) || \
    (defined(__BIG_ENDIAN__) && __BIG_ENDIAN__)
    return value;
#else
    return ffByteSwap(value);
#endif
}
```

调用点可直接改为 `ffReadLE(value)` / `ffReadBE(value)`，也可在过渡期间用只出现一次参数的宏转发。返回类型保持输入的确切无符号类型，函数可用于 `static_assert` 和 Windows 电池检测中的 `case` 常量表达式；不依赖 C++ 标准库的链接实现。按值传参也适合只读取的 packed 字段，不能改成会要求绑定引用的实现。

需要注意：原同序分支允许任意表达式并保留其值类别，上述函数在两种字节序都只接受指定类型且返回值。迁移前逐个审计调用，必要时显式转换到实际协议规定的宽度；不能使用隐式提升或宽度相同但类型不兼容的整数掩盖问题，也不能把结果用于依赖左值身份的场景。模板不负责修复原调用处潜在的未对齐读取，迁移这些调用时应单独核对。

### 验证

- 在格式化测试中覆盖各映射标签、可变/const 字符串、字面量、指针表达式、数值和 `FFstrbuf` 左值、`ff::FFlist<FFstrbuf>` 与缓冲区；确认类型、保存的地址和最终输出，验证有副作用的参数只执行一次。
- 在 Windows 注册表测试中覆盖整数、字符串缓冲区、`REG_MULTI_SZ` 和失败路径；增加编译期负例，拒绝 const 注册表目标、不支持的类型以及非字符串右值。对指针和数组的借用生命周期做 sanitizer 验证。
- 迁移 `tests/endian.c`、`tests/endian-bigendian.c`，保留伪大端编译期测试，同时覆盖 16/32/64 位的大小端分支、返回类型、常量表达式和单次求值；实际大端 CI 或交叉编译不能由伪大端测试代替。
- GCC、Clang 和涉及的目标平台均编译上述路径；检查迁移后的最终链接命令及符号，确认 `<type_traits>` 等头文件设施没有引入 C++ 标准库或 ABI 库链接。

## 构建、链接与语言兼容

1. CMake 同时启用 C 和 CXX；Apple 启用 OBJCXX。自有 `.c` 改 `.cpp`，`.m` 改 `.mm`，测试和入口文件也要覆盖；更新源码清单、模块 `*.c` glob、生成规则、脚本和 CI。第三方 C 单元及确实需要的 C 编译探测保留 C。
2. Windows 的 C++ 单元统一设置 C++20，其余平台的迁移单元使用 C++17；跨平台源码仍需兼容 C++17。Apple Objective-C++ 明确设置 17，`-fobjc-arc` 应作用于相应 Objective-C++ 单元，检查实际编译命令中最终生效的 `-std`。
3. 使用按语言区分的编译选项，为所有项目 CXX、OBJCXX 单元分别启用 `-fno-exceptions` 和 `-fno-rtti`；不仅覆盖 `libfastfetch`，也覆盖入口、测试和额外目标。迁移 debug、ASan、tracer、LTO 等原 C 编译选项及各平台链接选项。
4. 为 `fastfetch`、`flashfetch` 和测试目标明确控制链接驱动及库，验证 CMake 不自动带入 `libstdc++`、`libc++`、`libsupc++`、`libc++abi` 等。平台系统库及 Objective-C runtime 仍须正确链接；第三方动态库的传递依赖单独列报。静态链接配置也需检查归档成员和符号，不能只查看动态依赖。
5. 修复 C23 与 C++17 的差异：无序指定初始化、数组指定初始化、复合字面量及其生命周期、`_Generic`、隐式 `void*` 转换、字符串字面量 const 性、枚举转换、C 回调签名等。格式参数数组等需要足够长的生命周期，不能简单地取临时数组地址。`typeof`、statement expression 等如保留，要验证 GCC/Clang 的 C++ 模式；C 专用 builtin 需要替代。
6. 修订 C/C++ 链接边界和 CMake 的编译特性探测；不要将模板或 C++ 类包进 `extern "C"`。更新 `CONTRIBUTING.md` 中语言版本、文件命名、模块示例和构建说明。

## 实施节点与里程碑

迁移分为语言迁移和推荐的资源管理升级。**M6 是原始语言迁移目标，M8 是进一步完成列表与字符串 RAII 的目标**；RAII 不是仅通过 C++17 编译所必需的条件，是否将 M8 列为发布门槛需在项目启动时确定。本节按推荐顺序设计，避免把前文过渡期的手工列表误认为最终 RAII 设计。

```text
M0 基线 → M1 构建 → M2 公共设施 → M3 纵向试点
                                      ↓
M4 批量模块与检测 → M5 全平台语言迁移 → M6 语言迁移验收
                                                   ↓
                                      M7 非平凡元素列表 → M8 资源 RAII
```

每个节点以可运行版本或可验证构建作为检查点；平台不可用时记录阻塞和补测负责人，不把未运行写为通过。各批次及其直接依赖调用点必须一起提交，保持受影响平台的构建和行为可验证。临时混合阶段不能让 C 源文件包含 C++ 模板或类：保留旧 C 接口或使用明确的 C ABI 桥接；两套列表需使用不同名称，并按完整接口边界切换，不能将不同布局互相强转。每个检查点保留上一检查点作为回退基线；回退整批接口及调用点，不回退用户数据或配置。

### M0：建立基线与迁移清单

- **步骤**：记录当前提交、编译器/SDK、平台及构建开关；运行现有构建和测试。采集模块列表、典型文本及 JSON、配置生成、启动耗时和可执行文件大小基线。
- **步骤**：按目录及平台梳理文件语言、第三方边界、`_Generic`、模块注册与 prepare、列表元素类型、浅拷贝、静态/借用字符串和清理责任。标记 C 与既有 C++ 的 ABI 边界及尚无运行环境的平台。
- **里程碑**：形成逐平台验证矩阵、已知失败清单和可重复的对比样例；性能及体积使用同环境多次测量，发布前确定可接受回归预算和测量方法。
- **退出条件**：既有失败与迁移引入的失败可区分；对于无法取得基线的平台，记录原因及后续验证方式。

#### M0 执行记录（2026-11-30）

**范围**：源码基线为 `b39c099e0d47e68952e92a3c9bf5156017d2e8f1`，版本 `2.72.0`；执行前 Git 工作树无已跟踪改动。本文位于被 `.gitignore` 忽略的 `doc/*.md`，不在该提交中。未修改项目源码或安装依赖。

**实际验证矩阵**：

| 平台 | 编译器 | 构建和测试 | 状态与限制 |
|---|---|---|---|
| Windows x86_64，MSYS2 CLANG64 | Clang 23.1.5 | Release 构建成功；CTest 22/22 通过 | WinRT 头可用；EGL 未检测到；未测试 GCC |
| Linux x86_64，Arch WSL2，glibc 2.44 | GCC 16.2.1 | Release 构建成功；CTest 21/21 通过 | WSL 环境；VDPAU、EET、RPM、ImageMagick 6 未检测到 |
| 同上 | Clang 23.1.5 | Release 构建成功；CTest 21/21 通过 | 同上；这是 C 编译基线，尚非 C++ 迁移验证 |
| macOS / Objective-C、Android、FreeBSD、OpenBSD、NetBSD、DragonFly、MidnightBSD、Solaris/illumos、Haiku、GNU/Hurd | 对应平台 GCC/Clang | 未运行 | 本次无相应本机环境；由对应平台 CI/维护者补测，具体负责人待指定 |

现有工作流还覆盖 Linux ARMv7、i686、musl、Windows 等配置；本次没有执行这些变体、Windows GCC、静态链接、最小特性或 sanitizer。一次 Windows 构建及 WSL 不能替代物理设备或其他平台的基线。以上三次构建及测试未发现失败；可选库缺失是环境限制，不是构建失败。未测试的配置不能视为通过。

**构建参数和复现**：CMake 4.5.1、Ninja 1.13.2；三个隔离构建均使用 `Release`、`BUILD_TESTS=ON`、`SET_TWEAK=OFF`，其余取自动检测默认值，包括 `BUILD_FLASHFETCH=ON`、`BINARY_LINK_TYPE=dlopen`、`ENABLE_LTO=ON`、`ENABLE_ASAN=OFF`、内置 yyjson。实际编译命令中 Windows 为 `gnu23` 和 C++20、thin LTO；Linux GCC 为 `gnu2x` 和 LTO，Linux Clang 为 `gnu23` 和 thin LTO。可选依赖不同会影响跨环境比较。

在仓库根目录，分别以对应平台的 `BUILD` 指向**新的隔离构建目录**运行；Windows 设置 `CC` 为 `C:\msys64\clang64\bin\clang.exe`，另传 `-DCMAKE_CXX_COMPILER=C:\msys64\clang64\bin\clang++.exe`，Linux 分别设置 `CC` 为 `gcc` 和 `clang`：

```text
cmake -S . -B <BUILD> -G Ninja -DCMAKE_C_COMPILER=<CC> -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTS=ON -DSET_TWEAK=OFF
cmake --build <BUILD> --parallel 2
ctest --test-dir <BUILD> --output-on-failure --timeout 90
```

本次 Windows 构建实际使用 `--parallel 4`；Linux 各使用 `--parallel 2`。Windows 测试比 Linux 多一个 Windows 专用 `test-glob`。每次完整配置、构建和 CTest 输出及 CMakeCache 均保存在下述本地基线目录。

**命令行样例**：三个构建分别执行以下命令，均返回 0；JSON 能解析，模块类型依次为 `Version`、`CPU`、`Camera`。命令成功不代表所有硬件检测结果均成功；需比较 JSON 中各模块的 `result`/`error`。

```text
fastfetch --config none --list-modules
fastfetch --config none --list-features
fastfetch --config none --logo none --pipe true -s Version:CPU:Camera
fastfetch --config none --logo none --pipe true -s Version:CPU:Camera --format json
fastfetch --config none -s Version:CPU:Camera --gen-config -
```

执行时设置 `NO_COLOR=1`、stdin 为非交互输入，避免加载用户配置或进入交互界面。Windows 模块列表 76 行；三个生成配置均包含上述三个模块。Linux GCC 和 Clang 的模块列表、生成配置逐字节一致；不同平台的行尾和实际检测结果不要求逐字节相同。机器相关的原始输出仅保存在本地，不应直接公开。

**大小与启动样本**：采用上述 Release 构建，执行 `fastfetch --config none --logo none --pipe true -s Version`，Python `perf_counter` 测量启动至退出、输出丢弃；先预热 3 次，再顺序测 20 次。WSL 可执行文件位于 Windows 挂载盘；结果包含进程启动和文件系统影响。

| 环境 | `fastfetch` 字节 | `flashfetch` 字节 | 20 次中位 / 最小 / 最大（毫秒） |
|---|---:|---:|---:|
| Windows Clang | 2,212,352 | 1,374,720 | 16.191 / 13.592 / 18.513 |
| WSL Linux GCC | 2,674,056 | 1,557,832 | 12.500 / 11.591 / 13.509 |
| WSL Linux Clang | 2,456,472 | 1,541,496 | 13.469 / 12.513 / 16.594 |

该小样本仅作为同机、同构建选项的初始参考，不代表完整默认检测耗时，也不应跨操作系统比较。发布前需在安静环境重复测量并由维护者确定回归预算；目前**尚未确定数值门槛**。

**依赖基线**：对上述 Windows `fastfetch.exe` 检查 PE 导入，未发现直接导入 C++ 标准库或 C++ ABI DLL；Linux 两个 `fastfetch` 的 ELF `NEEDED` 仅为 `libm.so.6` 和 `libc.so.6`。这只覆盖当前二进制的直接动态依赖，不证明测试目标、静态归档、运行时加载或第三方传递依赖满足迁移后的约束。

**源码清单与风险入口**：

- `src` 中按扩展名计有 513 个 `.c`、26 个 `.cpp`、16 个 `.m`、332 个 `.h`、4 个 `.hpp`；其中 `src/3rdparty` 含 8 个 `.c` 和 14 个 `.h`。测试目录有 22 个 `.c`；模块发现匹配 76 个 `modules/<name>/<name>.c`。计数是文件清单，不代表所有文件都参与每个平台构建。
- `_Generic` 位于 `src/common/argType.h` 和 `src/common/endian.h`。构建按 `src/modules/*/*.c` 发现模块；Windows/Haiku 现有 C++ 与 Apple `.m` 位于 `CMakeLists.txt` 对应平台源码清单，迁移时须同步更新。
- 模块注册在 `src/modules/modules.c`；选项回调在 `src/common/option.h`，调度及固定对齐缓冲区在 `common/impl/commandoption.c`、`common/impl/jsonconfig.c`。prepare 路径涉及 CPUUsage、Command、DiskIO、NetIO、PublicIP、Top、Weather；结构命令与 JSON 路径均需核对。
- 列表宏扫描发现 **48 个显式首参数类型候选、482 处匹配**，包括 `FFstrbuf`、`FFGPUResult`、`FFDisplayResult`、`FFCameraResult`、`double` 和指针类型；该扫描不推断所有直接调用、宏展开及嵌套容器，不能视为完整类型审计。完整匹配和候选类型文件见本地基线目录。
- `src/modules/display/display.c` 存在有意的浅拷贝及排序；`src/common/FFlist.h` 使用 `realloc`/`memmove`/`qsort`；`src/common/impl/FFPlatform.c` 和 Camera 等处由调用者清理列表元素。这些都是切换非平凡析构前必须逐项复核的入口。
- `FFstrbuf` 的 `allocated == 0` 表示借用/静态内存；`detection/packages/packages_nix.c` 中存在指向其他缓冲区的借用视图，`detection/gpu/gpu.c` 等处还比较字符串指针身份。`ffStrbufInitMove`、`ffStrbufInitCopy`、自动清理宏及其调用点必须保留或重建明确所有权。
- 既有 C/C++ ABI 例如 `detection/camera/camera_windows.cpp` 用 `extern "C"` 包含 C 头；第三方 yyjson、sixel 保留 C ABI。`src/3rdparty` 另含 display-library、pawnio、widecharwidth，需按各实际构建和许可证保留边界。

**原始记录位置**：本次会话的 `files` 目录为 `C:\Users\zhang\.copilot\session-state\ace459a8-f77f-4743-ab7a-aecb8867a362\files`。`m0-build-clang`、`m0-build-linux-gcc`、`m0-build-linux-clang` 为隔离构建；`m0-*-build.log`、`m0-*-ctest.log` 及 Windows 的 `m0-configure.log`/`m0-build.log`/`m0-ctest.log` 为日志；`m0-*.out`/`.err` 和 `m0-*-startup-ms.json` 为输出及计时样本。`m0-list-inventory.txt`、`m0-list-types.txt`、`m0-ownership-candidates.txt`、`m0-language-boundaries.txt` 是可搜索的候选清单，不替代逐调用点审计。会话目录不属于版本库；长期使用前应按项目流程保存基线，并检查输出是否含机器相关信息。

**M0 状态**：已完成上述三种环境的实际基线与初始清单；其他平台、功能变体及全部列表所有权的逐项核实仍待补充，不能标记为全平台完成。后续负责人和性能预算待项目维护者确定。

### M1：建立混合语言构建

- **步骤**：启用 CXX 及 Apple OBJCXX；Windows 统一 C++20，其余平台采用 C++17，配置语言专属标志、ARC、链接方式、模块发现和测试目标。C 源继续编译；不提前移除仍需要的 C 编译探测。
- **里程碑**：最小的 C++17、现有 C++20、Objective-C++ 和第三方 C 边界样例可构建和链接；`fastfetch`、`flashfetch` 及测试目标的实际编译、链接命令可检查。
- **退出条件**：受影响目标的命令显示正确语言、标准、`-fno-exceptions`、`-fno-rtti`；平台系统库正常，直接 C++ 库和 ABI 库不进入链接。当前功能和已有测试不回退；未具备平台环境的项目留待相应 CI 验证。

**M1 执行记录**：

- Windows Clang Release 构建成功，CTest 23/23 通过；现有 Windows C++ 和新增边界测试的编译命令均为 GNU C++20，且关闭异常和 RTTI。
- WSL Arch Linux GCC 和 Clang Release 构建成功，各自 CTest 22/22 通过；新增边界测试使用 GNU C++17，且关闭异常和 RTTI。
- WSL Arch Linux Clang Debug 启用 tracer 后，C++ 边界测试构建并通过；编译命令包含 `-finstrument-functions` 和调试帧指针选项。
- 上述三种构建的模块列表与 M0 基线一致；隔离夹具验证了 `.cpp` 模块发现、编译以及同时存在 `.c` 和 `.cpp` 时的配置错误。
- 检查了 `fastfetch`、`flashfetch` 和 C++ 测试的链接命令及 Windows 导入表/Linux 动态依赖，未发现直接链接 C++ 标准库或 C++ ABI 库。
- 已调整固定 GCC 的 CI 编译器安装和选择、i686 C++ 架构标志以及 NetBSD/OpenBSD Clang 的 C++ 编译器选择。这些 CI 配置，以及 Apple Objective-C++/ARC、Android 和其他平台，尚未在对应环境验证，因此 M1 尚不能标记为全平台完成。

### M2：迁移公共基础设施

- **步骤**：实现过渡期的类型化列表，保留明确的手工元素所有权；迁移 `_Generic`、数组/格式参数辅助设施和 C++ 不兼容的公共头。保留 C 调用者所需的旧接口或桥接。
- **里程碑**：列表、格式化、Windows 注册表类型映射及字节序有类型安全的 C++ 接口；新旧边界不会把对象或函数指针强转成不兼容类型。
- **退出条件**：相关列表、格式化、字节序测试通过，包括错误、单次求值和模拟大端；检查两种字节序的类型约束和 C++17 常量表达式。确认类型化列表暂不接收非平凡元素，后续 RAII 不得绕过此限制。

**M2 进行中**：

- `common/impl/FFlist.cpp` 已改为 C++ 编译，对现有 C 调用者保留 C 链接。过渡期类型化列表位于 `common/FFlist.hpp`，使用 `ff::FFlist<T>`，与旧 `FFlist` 并存；两者不通过强转互换。它通过成员函数显式管理容器和元素资源，提供类型化访问、扩容、插入、移除、查找、排序和所有权转移；仅接受平凡且不超出 `malloc` 对齐能力的元素。容量和分配失败不破坏已有列表；临时分配使用 `FF_AUTO_FREE`，转移到列表后由列表负责释放。
- `common/endian.h` 保留 C 的 `_Generic` 路径，为 C++ 提供有类型约束的 `constexpr` 函数及单次求值转发。修复了 glibc 的 C++ `memrchr` 重载与公共头声明冲突。
- 新增 C++ 格式化和 Windows 注册表参数接口及类型安全的数组长度检查；Windows 字体检测已改为 C++，用具名参数数组和 `ffRegArg` 调用原有 C 注册表接口。`FFRegValueArg` 的目标现在是可写 `void*`。Windows 实际注册表读取、错误路径和字体 JSON 输出已验证，后者与 M0 基线一致。
- 格式化已提供类型化字符串列表到旧 C 列表的只读借用视图，供普通格式、条件和 Lua 消费；视图生命周期和底层列表稳定性由调用者保证，注册表写入不使用该视图。
- Windows 注册表的类型化字符串列表使用单独的可写桥接：该 `REG_MULTI_SZ` 值读取、转换和临时列表构造成功后才销毁并替换旧元素，其处理失败则保留旧列表；多值读取不会回滚已处理的值。调用者负责释放新元素。Windows 临时注册表项测试覆盖单值和多值读取、UTF-16、空值、未终止字符串、奇数字节、类型不匹配、各阶段分配失败及临时资源清理。
- Codec 模块入口已迁为 C++，以类型化列表和借用视图提供自定义格式参数；旧检测接口仍使用 C 列表。模块注册回调改用签名匹配的适配函数，列表分配失败时报告错误并返回失败。Windows 的模拟检测测试覆盖了空列表、非空列表及分配失败；真实设备的默认、自定义、Lua 和 JSON 输出与迁移前一致。Linux GCC 和 Clang 的真实设备文本及 JSON 输出已验证，两者 JSON 一致。
- Windows Clang 已通过列表视图的空列表、非空列表、条件和 Lua 测试，并验证 Lua 动态库缺失时测试明确跳过。Linux GCC 和 Clang 也已通过最终版列表视图和 Lua 测试。
- Windows Clang Release 的 30 项测试通过；Linux GCC 和 Clang Release 各 28 项通过，列表约束负例的诊断另行核验。独立的 Linux GCC/Clang 测试验证了内存不足时列表不变，且列表操作通过 ASan/UBSan。Windows 导入表、Linux 链接命令及动态依赖中未发现直接依赖 C++ 标准库或 ABI 库；实际大端设备和其他平台仍需验证。
- 尚未完成：剩余 C `FF_ARG` 调用点迁移、旧 C 注册表列表分支及其他列表元素和所有权审计；M2 不能标记为完成。

**迁移期间的所有权约定**：局部纯 `malloc` 资源继续使用 `FF_AUTO_FREE`；不要仅为替代容器内部的 `free` 而建立 `FF_AUTO_FREE void* data = list.data` 这样的别名。容器及其持有的元素资源应有真正的 RAII 所有者，并在成功、提前返回和部分失败路径一致清理。当前 `ff::FFlist<T>` 本身仍是显式生命周期的过渡类型，Camera 使用不可复制的局部所有者负责列表及字符串；它不是 M8 中已完成析构和移动语义的通用容器。

### M3：完成跨层试点

- **步骤**：以 Camera 打通 common、detection、module、注册及调度；各平台实现和 `nosupport` 一起迁移。再试点一个带专用检测选项和 prepare 阶段的模块，验证请求数据与两次采样配置一致。
- **里程碑**：继承式选项、构造/销毁、文本、JSON、配置生成和 prepare 均通过真实调用链；对应平台旧入口与新入口不存在重复注册。
- **退出条件**：试点的默认值、模块顺序、格式参数、错误及输出与基线一致；空结果、部分结果失败、可选 JSON 功能和重复模块路径均完成测试。固定栈缓冲的大小、对齐与具体析构受编译期检查。

**M3 试点进行中**：

- Codec 的选项行为已实现为 `FFModuleOptions` 的派生类，旧 C 回调只负责构造、转换和派发；构造有大小和既有 `alignas(uint64_t)` 对齐约束，析构明确调用具体类型。通用纯虚调用失败处理已从 WinRT 移到公共代码，避免依赖 C++ ABI 库。
- Camera 的 module 层已迁为 C++，使用继承式选项及类型化格式参数。Camera 与 Codec 共享 `FFModuleOptionCallbacks<T>`：它将旧 C 调度器的存储地址还原成具体对象，再转换为基类派发；调度器迁到 C++ 后不再需要这一过渡层。
- Camera 的 detection 接口及各平台实现已切换为 `ff::FFlist<FFCameraResult>`；Apple 实现使用 Objective-C++。列表分配失败显式返回错误，module 层以 RAII 清理列表及其字符串，包括检测返回错误时已有的部分结果。Windows 设备集合及 Android 检测资源也在退出路径释放。
- Windows 全量构建及 40 项测试通过，模拟测试验证部分结果错误路径的资源释放；实际设备检测及列表分配失败已验证。Camera module、无平台支持实现及模拟测试通过 GNU C++17 语法检查。本轮 Linux 测试按要求暂停；Android、Apple 和其他非 Windows 平台实现尚未编译或运行验证。
- DiskIO module 已迁为 C++，在 `FFModuleOptions` 上增加默认空的 `prepare` 虚方法；旧 JSON 和 `--structure` 准备路径通过具体类型的过渡适配器构造、解析、准备和销毁选项，检测接口暂保留 C 数据类型。Windows 模拟检测覆盖两种路径的两次同配置调用、速率/累计配置、等待时间归一化、JSON 生成、错误和排序后的文本；真实磁盘测试验证两条路径使用相同的名称过滤。Windows 全量构建及 46 项测试通过，GNU C++17 语法检查通过，且不直接链接 C++ 标准库或 ABI 库；Linux 测试暂停。
- DiskIO 检测目前沿用单一全局基线：不同配置的重复 DiskIO 模块不能各自持有独立的首次采样；目前的重复模块测试仅覆盖相同配置。需要后续迁移检测状态并测试不同配置，不能据此宣布 M3 完成。
- Windows 全量构建及 39 项测试通过；Camera 模拟测试覆盖正常设备、空结果、检测错误、配置解析和生成、格式化及 JSON，选项测试覆盖多重继承的回调派发。真实设备默认文本与迁移前一致，重复 Camera 的 JSON 数据已验证。Camera、Codec 和相关测试通过 GNU C++17 语法检查；Windows 可执行文件没有直接依赖 C++ 标准库或 ABI 库。本轮 Linux 测试按要求暂停。
- Windows 全量构建及 36 项测试通过，覆盖非零基类偏移、重复构造和析构、超大/过度对齐负例、Codec 的配置解析、配置生成、JSON、格式化和分配失败；真实 Codec 文本及 JSON 输出与先前基线一致。另以 GNU C++17、`-O0`、无 RTTI/异常及 C 链接器运行独立选项测试。
- Linux GCC 和 Clang Release 全量构建及各 32 项测试通过，真实设备 Codec 文本与 JSON 可用，两个编译器的 JSON 一致；二进制没有直接依赖 C++ 标准库或 ABI 库。Codec 模拟测试仍仅在 Windows 注册：Linux LTO 优化会绕过该测试的链接器替换，不能直接启用。
- Camera 的非 Windows 平台实现、DiskIO 不同配置的重复采样状态、通用调度器和其他模块仍需验证或迁移，Codec 检测选项仍是旧 C 数据；M2 和 M3 均不能标记为完成。

**本轮提交与验证记录**：

| 阶段 | 提交 | 实际范围 |
|---|---|---|
| M1 | `294203000` | C/C++ 混合构建、平台语言设置及基础测试 |
| M2 | `9779d3430`、`cd56d16a1`、`f1927d86a` | 类型化列表、字节序、类型化格式/注册表参数和只读列表视图 |
| M2/M3 | `05fe2614d`、`21b6c65eb`、`affb99b4b` | Codec、注册表多字符串写入桥接、继承式选项试点 |
| M3 | `98995466b`、`a2055104c` | Camera 选项、模块及各平台检测接口迁移；非 Windows 实现待验证 |
| M3 | 本次 DiskIO 变更 | 带检测选项的 prepare 桥接；尚未把检测状态从全局变量迁到各模块实例 |

- 最近一次完整 Windows Clang Release 构建和 CTest 为 46/46。构建目录为本会话的 `files/m1-build-win`，执行 `cmake --build <build-dir> -j 4` 和 `ctest --test-dir <build-dir> --output-on-failure -j 4`；另外以 GNU C++17、`-fno-exceptions -fno-rtti` 对 DiskIO 和选项测试源码进行了语法检查。`MODULE_DISABLE_DISKIO=ON` 的独立 CMake 配置验证其测试目标和测试条目不注册，**未在该配置完整构建**。
- 提交前再次构建 `fastfetch`、`fastfetch-test-diskio-cxx` 和 `fastfetch-test-option-cxx`，用 `ctest --test-dir <build-dir> -R '^test-(diskio-cxx-.*|option-cxx(-invalid-(size|alignment))?)$' --output-on-failure` 复核，9/9 通过。
- DiskIO 模拟测试通过 `ffPrintJsonConfig` 和 `ffPrepareCommandOption`/`ffPrintCommandOption` 真实调度路径检查 prepare 和检测收到的 `namePrefix`、`waitTime`、`detectTotal`、格式配置；还检查重复的相同配置、结果/错误、配置生成和格式化排序。两阶段模拟函数是链接器替换，不证明实际磁盘计数差值计算。真实 Windows 磁盘另行验证 JSON 和 `--structure` 两条路径的名称过滤；动态读写计数不能逐字节比较。
- Camera 的 Windows 模拟测试覆盖正常、空、错误及部分结果失败，后者检查字符串释放。曾用临时、依赖本机相机的测试实际注入检测列表分配失败并通过；该测试不作为常驻 CTest，因为依赖设备且执行耗时。真实设备的默认文本和 JSON 与先前基线所检查的字段一致，重复 Camera JSON 也已验证。
- 最近一次 Linux GCC/Clang 各 32 项通过是在 Camera 和 DiskIO 后续迁移之前，不能视为它们的 Linux 验证。尝试将 Codec 的 Windows 模拟测试注册到 Linux 后，两种 LTO 构建均未按预期使用检测桩，因此未启用该测试；真实 Linux Codec 文本和 JSON 曾单独验证。按当前要求暂停新的 Linux 测试。
- Windows 主程序及相关测试的实际链接命令和 PE 导入表未发现**直接**链接 C++ 标准库或 ABI 库；该检查不涵盖所有平台、静态归档或第三方传递依赖。Apple/Android/BSD 等目标及 Camera 迁移后的 Linux 构建仍需相应环境补测。
- 本文 `doc/cpp.md` 被仓库的 `/doc/*.md` 忽略，本地修改不会自动进入代码提交；现有忽略策略未更改。记录中的设备输出与会话构建目录是本机验证数据，不应作为跨机器的固定基线。

### M4：按模块批量迁移

- **步骤**：以模块及其全部平台 detection 实现为批次迁移；先迁公共头和直接调用者，再迁注册、配置及测试。同步拆分 detection 对 module 选项的不必要依赖，并保留借用数据的生命周期。
- **里程碑**：每批模块都使用继承式选项及类型化接口，模块禁用、帮助和默认顺序仍正确；已有平台实现和不支持分支均有明确去向。
- **退出条件**：每批通过受影响平台的构建、目标测试及样例输出对比；部分平台只能交叉编译时明确标注，待运行验证。完成批次后检查没有遗留旧签名或函数指针强制转换。

### M5：完成自有代码语言迁移

- **步骤**：迁移剩余 common、入口、测试、平台工具与 Objective-C 文件，更新源码清单、脚本、模块 glob、文档及 CI。移除旧 C 与新 C++ 接口之间不再使用的桥接。
- **里程碑**：所有项目自有原 C 文件迁为 C++，在 Windows 以 C++20、其他平台以 C++17 编译；原 Objective-C 文件均以 Objective-C++17 编译；原有 C++ 文件保持各自原标准。第三方 C 保持单独的 C 编译边界。
- **退出条件**：源码及构建清单无遗漏或重复编译；正常、精简功能及模块禁用配置在可用平台上构建通过。所有既有平台均有测试结果或明确未验证记录。

### M6：语言迁移验收

- **步骤**：执行下方完整验收矩阵，并清理已不使用的过渡接口；文档、构建脚本与实际代码一致。
- **里程碑**：满足原始语言、继承、模板、编译器及链接约束；行为与基线一致，未解决的问题及不可验证平台有明确记录。
- **退出条件**：所有计划列为发布门槛的平台和配置通过；如有例外，明确标注并单独决定是否发布，不能将部分通过表述为全平台通过。

### M7：让列表具备非平凡元素能力

- **前置**：M6 已通过，或涉及的接口边界已完整迁到 C++。此时 `FFstrbuf` 仍维持手工所有权，避免在列表尚不能正确搬运它之前加入析构函数。
- **步骤**：实现按 C++17 生命周期规则构造、移动和销毁元素的列表路径；处理容量溢出、分配失败、移动、插入、删除、排序和部分构造。明确哪些 API 仍是过渡期的手工清理语义，避免重复清理。
- **步骤**：先替换依赖字节复制的调用；例如 Display 的排序副本改为借用指针或索引，不能浅复制拥有资源的结果。审计嵌套列表、外部句柄及指针元素：析构指针本身不释放其所指资源。
- **里程碑**：使用带计数构造/移动/析构的测试类型验证容器生命周期；现有平凡类型使用者仍保持行为。
- **退出条件**：非平凡类型扩容、排序、失败路径及嵌套资源测试通过；受支持平台的 ASan/UBSan 检查无新增问题。此节点不宣称项目已全部完成自动元素清理。

### M8：切换 `FFstrbuf` 与 `FFlist<T>` 到 RAII

- **前置**：M7 的非平凡元素容器能力和相关调用点审计完成；不能只给 `FFstrbuf` 加析构而继续对包含它的对象使用 `realloc`、`memcpy` 或 `qsort`。
- **步骤**：`FFstrbuf` 默认构造为空，析构仅释放所拥有的堆内存；删除隐式复制，提供 `noexcept` 移动和可报告失败的显式深复制。保留静态/借用字符串、指针身份依赖和合法的 moved-from 状态。
- **步骤**：`FFlist<T>` 构造为空，析构已构造元素并释放存储；删除隐式复制、提供 `noexcept` 移动。按资源所有权逐批调整结果类型、手工清理和清理宏；统一切换每条完整对象生命周期，不能同时由旧守卫和新对象各自拥有同一资源。
- **步骤**：审计自动、静态及嵌套对象，初始化辅助函数、清空/重用、返回值、借用数据和错误路径。同步调整前文 Camera 等过渡示例及类型约束；检查静态对象初始化/析构是否引入 C++ ABI 依赖。
- **里程碑**：真实模块的正常、提前返回和部分检测失败均由明确的 RAII 所有者清理；手工生命周期过渡代码被删除或限定在有文档的非拥有边界。
- **退出条件**：移动前后、借用/拥有字符串、嵌套容器和失败注入测试通过；不发生重复释放、泄漏或无效借用。再次运行完整验收矩阵及性能对比，且不引入直接 C++ 标准库或 ABI 库链接。

## 完整验收矩阵

- GCC 和 Clang 分别构建，覆盖 Linux、Windows、macOS、Android、BSD、Solaris/illumos、Haiku、GNU/Hurd 等现有目标；区分实际运行、交叉编译和未验证平台。覆盖默认、最小特性、模块禁用、动态/静态及已有关键构建变体。
- 使用 `cmake -S . -B <build-dir> -DBUILD_TESTS=ON`、`cmake --build <build-dir>`、`ctest --test-dir <build-dir> --output-on-failure` 运行对应构建；记录平台、编译器、选项、每条命令及结果。交叉编译时测试须在目标设备或模拟环境执行，不能把编译测试程序视为通过。
- 对比迁移前后的 CLI、JSON、配置生成、翻译、模块列表与禁用行为；对时间、硬件状态等动态字段归一化。各系统上抽查真实检测结果。
- 检查实际编译和链接命令、直接依赖、未定义符号及静态归档成员；支持的平台运行 ASan/UBSan。按 M0 方法对比二进制大小和启动耗时，超过预算时定位回归并作发布决策。

迁移前不应声称上述矩阵已通过；各平台的编译器、系统 SDK、工具链和第三方库可用性需在实施时逐项验证。
