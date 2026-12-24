# 兼容层与第三方来源

`include/` 与 `compat/cpp/` 是 neo-ultralight 为公开 Ultralight C/C++ 及 JavaScriptCore 接口编写的兼容声明和轻量内联适配，不包含 Ultralight 官方运行库、WebCore 或 AppCore 二进制。`compat/ultralight-java-reborn/` 仅包含对上游项目的补丁和对接说明，不包含上游源码。

项目代码按根目录 `LICENSE` 的 Mozilla Public License 2.0 提供。兼容层的接口名称与结构以公开 SDK 文档及 Ultralight Java Reborn 的调用需求为依据；上游项目及 `third_party/` 中的第三方代码保留各自许可证，不由本项目重新授权。

- Ultralight 接口参考：https://ultralig.ht/
- Java 对接目标：https://github.com/CCBlueX/ultralight-java-reborn ，`v0.3.0`，提交 `6c41e6c0db629f9e3703c14bb6a56e5e661f6261`。
- MinGW 对 Java Reborn `Buffer.cpp` 的对齐分配适配包含在应用补丁中，使用 `<malloc.h>` 提供的 `_aligned_malloc`/`_aligned_free`，不与 `std::free` 混用。
- C++ `String` 通过 UTF-16 C API 传递，避免额外的 C++ 字符串分配/转换及异常穿过 C ABI。
