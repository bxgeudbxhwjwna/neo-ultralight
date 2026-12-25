# neo-ultralight

用 Rust 编写的实验性轻量 HTML UI 运行时，提供部分 Ultralight 2.0 兼容 C ABI 和头文件兼容层，**不是完整的 Ultralight 或浏览器替代品**。

## 当前实现

- `html`（默认）：litehtml 负责 HTML/CSS 布局，litehtml/tiny-skia 在 **CPU** 上生成 BGRA8 像素。
- `javascript`（默认）：通过 rquickjs 使用 QuickJS，提供脚本执行及部分 JavaScriptCore/JNI 所需接口。
- `dx12`（可选）：wgpu 提供 Direct3D 12 BGRA8 纹理上传、回读、GPUDriver ABI 及显示路径；`include/neo_ultralight/gpu.h` 是独立 C 接口。旧 `gpu` feature 保留为 `dx12` 的兼容别名。
- `opengl` / `vulkan`（可选）：复用游戏当前 GL context 或 Vulkan device，输出真实共享 `GLuint`/`VkImage`，用 GPU fence/timeline semaphore 交接帧。游戏直接采样 UI，画面合成无需经过 CPU；详见 [`docs/GPU_BACKENDS.md`](docs/GPU_BACKENDS.md)。
- `include/` 与 `compat/cpp/` 提供 C API 及供 Ultralight Java Reborn JNI 编译使用的部分 C++ 头文件。

**启用 `dx12` 也不等于 GPU HTML 栅格化**：HTML/CSS 仍先在 CPU 栅格化，GPU 路径负责后续纹理处理和显示，且没有自动创建交换链。完整浏览器 API/DOM、网络与存储栈、复杂 CSS 滤镜、完整 GPUDriver 着色器以及多线程渲染均未完成，不能按完整浏览器能力使用。

## 直接运行

新设备恢复、工具链准备和迁移范围见 [`MIGRATION.md`](MIGRATION.md)。安装 Rust 1.101+ 和匹配的 C/C++17 工具链后，在仓库根目录执行：

```sh
cargo run --locked --example smoke
```

该命令实际加载 HTML/CSS、执行 QuickJS、检查 BGRA 像素并生成 `target/neo-ultralight-smoke.png`。它是离线、无窗口的可运行示例，不需要 JDK、官方 Ultralight DLL 或 DX12；可用第一个命令行参数指定其他 PNG 输出路径。

## Windows 构建与测试

需要 Rust 1.101 或更新版本，以及与 Rust target 匹配的 C/C++17 工具链；litehtml 和 QuickJS 的本地编译也依赖该工具链。以下命令在仓库根目录执行：

```powershell
# 默认：html + javascript
cargo build --release
cargo test

# 仅增加 Direct3D 12 路径
cargo build --release --features dx12
cargo test --no-default-features --features dx12

# 启用全部特性（DX12、OpenGL、Vulkan 等）
cargo test --all-features
cargo build --release --all-features
```

默认 release 动态库为 `target\release\neo_ultralight.dll`，同时生成 Rust 库、静态库和导入库；Cargo 会在启用的特性变化时重新构建。GPU 测试仍要求可用的 DX12 适配器，不能把编译通过当作实际 GPU 渲染验证。

`tests/c_api_smoke.c`、`tests/gpu_c_smoke.c` 和 `tests/gpu_driver_c_smoke.c` 是独立 C 程序，不会被 `cargo test` 自动执行；需分别用 C 编译器编译，并链接相应构建产物、配置 DLL 搜索路径。GPU smoke 在没有 DX12 适配器时只验证错误处理并退出，不代表 GPU 路径通过。

## Ultralight Java Reborn 对接

目标接口是 Java Reborn 0.3.0 对应的 Ultralight 2.0 C++/JavaScriptCore JNI 层。当前仓库不包含 Java 工程，只提供最小补丁。已在固定上游提交上验证 49 个 JNI C++ 源编译链接、定制 Java → JNI → C ABI smoke，以及使用预编译原生库的 Gradle `assemble`；**这不代表官方完整 example 或完整 SDK 兼容已通过**。需要先完成适配，不能只替换官方 SDK 的 DLL：

1. 先运行 `cargo build --release --features dx12`，再构造 SDK 风格目录：将本项目的 `include/` 和 `compat/cpp/` 都加入头文件搜索路径（或合并到该目录的 `include/`），把 `neo_ultralight.dll` 和对应导入库放入运行时 `bin/`、链接用 `lib/`。Java Reborn 的 `Platform.h` 无条件引用 GPUDriver 导出，因此这里不能只构建默认特性。
2. 修改 `modules/platform-jni/src/main/c/cmake/Ultralight.cmake` 中的 `ultralight` 链接目标：保留上述头文件与库目录，把默认的 `AppCore Ultralight UltralightCore WebCore` 改为 `neo_ultralight`。
3. 修改 `UJRJniPlatformProvider.java` 的 `ULTRALIGHT_LIBRARIES`，只加载 `neo_ultralight`，而不是依次加载四个官方运行库。
4. 在 Java Reborn 根目录按其现有 Gradle 参数构建并测试，例如（`$sdkDir`、`$runtimeDir` 指上述适配目录）：

   ```powershell
   .\gradlew.bat "-Pujr.ultralightSdk=$sdkDir" assemble
   .\gradlew.bat "-Pujr.ultralightDirectory=$runtimeDir" :examples:ultralight-java-reborn-example-smoke:run
   ```

这些 Java 命令只是适配后的验证入口，不表示当前版本已经通过。即使 smoke 可运行，也仍需逐项检查未实现的 Ultralight、JavaScriptCore 和 GPU 接口；不得据此宣称完整 API 兼容。
