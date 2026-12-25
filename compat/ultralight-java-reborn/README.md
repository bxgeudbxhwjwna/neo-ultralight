# Ultralight Java Reborn 最小适配补丁

`0001-use-neo-ultralight.patch` 适用于上游提交 `6c41e6c0db629f9e3703c14bb6a56e5e661f6261`，修改五个文件：

1. `Ultralight.cmake`：CMake 只链接 `neo_ultralight`；
2. `CMakeLists.txt`：修正 JNI DLL 输出名，并让 MinGW 在链接时拒绝未解析符号；
3. `Buffer.cpp`：MinGW 使用配对的 `_aligned_malloc` / `_aligned_free`，显式包含 `<malloc.h>`；
4. `Platform.cpp`：替换或回收 GPUDriver 时，先释放平台持有的资源，再析构 Java 原生包装器；
5. `UJRJniPlatformProvider.java`：只从运行时 `bin/` 加载 `neo_ultralight.dll`。

这是直接替换，不再兼容官方四库 SDK。

在干净的 Ultralight Java Reborn 根目录应用：

```sh
git apply --check /path/to/0001-use-neo-ultralight.patch
git apply /path/to/0001-use-neo-ultralight.patch
```

先构建包含 GPUDriver 导出的动态库；默认特性不足以链接 Java Reborn 的 `Platform.h`：

```powershell
cargo build --release --features dx12
```

Windows SDK 目录需按下述布局准备；`include/` 是合并树，不是两个独立的包含目录：

```text
sdk/
  include/                    # 合并 neo-ultralight/include/* 与 compat/cpp/*
  lib/libneo_ultralight.dll.a # 链接用导入库
  bin/neo_ultralight.dll      # Java 运行时加载
```

构建 JNI 时通过现有的 `ujr.ultralightSdk` Gradle 属性或 `ULTRALIGHT_SDK` 指向 `sdk/`；运行 Java 时让 `JniPlatformOptions.ultralightDirectory` 指向同一目录。

此最小补丁保留上游许可证安装规则；执行原生 install/assemble 时，`sdk/license/LICENSE.txt` 与 `sdk/license/NOTICES.md` 仍须存在。已验证补丁可应用到指定上游提交、全部 49 个 JNI C++ 源可编译并链接，以及直接 Java → JNI → C ABI 的 HTML/JavaScript/位图 smoke 可通过。Gradle `assemble` 使用预编译原生库导入方式验证过；官方完整 example 还依赖本轻量后端未实现的 HTTP、Cookie、fetch 和 WebSocket，不能据此宣称完整 example 或完整 SDK 兼容已通过。
