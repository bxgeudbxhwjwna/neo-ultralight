# 新设备恢复与运行

远程备份：`https://github.com/bxgeudbxhwjwna/neo-ultralight`，分支 `main`。

## 最短恢复路径

1. 安装 Git 和 Rustup，将 Rust stable 的 `x86_64-pc-windows-gnu` toolchain 设为默认。当前源码要求 Rust 1.101 或更新版本。
2. 安装 **MSYS2**，打开 **MSYS2 UCRT64** 终端并安装 GNU C/C++17 工具链：

   ```sh
   pacman -S --needed mingw-w64-ucrt-x86_64-toolchain
   x86_64-w64-mingw32-g++ --version
   x86_64-w64-mingw32-gcc -print-file-name=libgcc_eh.a
   ```

   最后一条命令必须输出已存在文件的路径，不能只回显 `libgcc_eh.a`。普通 PowerShell 中还需把 `C:\msys64\ucrt64\bin` 加入 `PATH`；默认特性会编译 litehtml 和 QuickJS，只有 Rust 编译器还不够。旧版 w64devkit 可能缺少此链接库，不建议作为新设备的首选工具链。
3. 在新设备配置自己的 GitHub 凭据，然后执行：

   ```powershell
   git clone https://github.com/bxgeudbxhwjwna/neo-ultralight.git
   cd neo-ultralight
   cargo run --locked --example smoke
   ```

成功时会输出 `PASS`、标题、JavaScript 结果 `42` 和背景像素，并生成 `target/neo-ultralight-smoke.png`。这是离线、无窗口的可执行 Demo，不依赖 JDK、DX12、网络 HTML 或官方 Ultralight DLL。可用第一个参数指定其他 PNG 输出路径。

## 云端包含与不包含的内容

- 包含：Rust 源码、固定依赖锁文件、C/C++ 头文件兼容层、Java Reborn 补丁、测试、示例和文档。`litehtml-sys` 直接使用 crates.io 的上游源码，无需复制旧机器的 `target/`。
- 不包含：GitHub 凭据、Rust/MinGW/JDK 安装、Cargo 下载缓存、旧会话临时目录中的 Java 验证工程、`target/` 构建产物、Java 崩溃日志和约 565 MiB 的 `.mdmp` 转储。凭据不应写入 Git；工具链需在新设备重新安装。
- 本仓库不内嵌 Ultralight Java Reborn 上游源码。Java 对接时需另行克隆其固定提交 `6c41e6c0db629f9e3703c14bb6a56e5e661f6261`，然后按 `compat/ultralight-java-reborn/README.md` 应用补丁。

## 已验证边界

- 真实 Java → JNI C++ → neo-ultralight C ABI smoke 已通过：49 个 JNI 源编译链接，HTML 标题、QuickJS 求值、BGRA 像素和 JavaScript 异常传递均符合预期。
- Java 验证使用了 JDK 21 和 `-Xcheck:jni`，但该验证工程与上游生成头文件位于旧会话临时目录，因此不是新设备的一条命令测试。
- 默认 Demo 验证 CPU HTML/CSS 渲染和 QuickJS，不代表完整浏览器、HTTP、Cookie、DOM、完整 Ultralight SDK 或 DX12 路径已经验证。
