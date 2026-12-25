# OpenGL / Vulkan 原生 UI 纹理

启用 `opengl` 和/或 `vulkan` feature。这两个后端复用**游戏自己的** GL context/share group 或 Vulkan device/queue，返回真实 `GLuint`、`VkImage`/`VkImageView`，不使用 `wgpu` 在另一个设备上创建纹理，也不注入 DLL 或接管交换链。

## “零拷贝”的准确范围

- HTML/CSS 仍由 litehtml/tiny-skia 在 CPU 栅格化；本功能不是 GPU HTML 栅格化器。
- GL 将预乘 BGRA 字节通过 `glTexSubImage2D` 直接上传到游戏采样的 `GL_RGBA8` 纹理，没有额外 source/output blit。
- Vulkan 将每行写入 `HOST_COHERENT` staging buffer，再 `vkCmdCopyBufferToImage` 到设备本地的 `VK_FORMAT_B8G8R8A8_UNORM` 图像。只有 UI 像素上传，不存在 UI 或游戏画面的 GPU→CPU 回读。
- 游戏在自己的 renderer 中采样该 UI 纹理/图像并合成，游戏帧始终留在 GPU。Vulkan 的 `ulViewGetRenderTarget().texture_id` 为 0，因为 64 位 `VkImage` 不能截断到旧 ABI 的 32 位 ID；必须使用 `neoGpuGetViewFrame`。

## 通用调用顺序

```c
neoGpuUseOpenGL(&config, &error); // 或 neoGpuUseVulkan，游戏初始化时一次
ULView view = ulCreateView(renderer, session, width, height, view_config);
/* HTML/输入发生变化后： */
ulRendererRender(renderer);
NeoGpuFrame frame = neoGpuGetViewFrame(view, &error);
/* 按下文同步，在游戏的 draw/compute 中采样 frame.texture。 */
neoGpuFreeError(error);
```

`neoGpuGetViewFrame` 只读取已发布帧，不隐式重绘/重传。`serial` 标识后端注册期间的新内容，不是消费 lease。静态 View 不必重复上传；但每次包含 UI 采样的游戏提交都必须先查询一次，并归还这次查询对应的同步对象/值。纹理、图像、image view 都由后端拥有，直到 View resize/destroy；游戏不得销毁它们。切换/禁用后端或销毁 View 前，游戏必须完成全部消费；后端销毁时允许 GPU 等待，不在正常帧路径做 CPU 回读。

## OpenGL 3.3+

`NeoOpenGLConfig` 提供当前 context 的 `get_proc_address` 和 `is_current`。库内所有 GL 调用必须在创建后端的同一线程、对应 context current 时进行。游戏可在同 context 或同 share group 的另一个渲染线程采样，但跨 context 必须使用以下 fence，不可并发重写纹理。

每帧：

1. `ulRendererRender` 生成 UI 纹理；`neoGpuGetViewFrame` 返回内容 `serial` 和本次消费 lease 的 producer `GLsync`。每次查询都创建新 fence 并转移所有权，即使 `serial` 没变；每个实际消费提交查询一次。
2. 游戏在消费 context 中调用 `glWaitSync((GLsync)frame.synchronization, 0, GL_TIMEOUT_IGNORED)`，随后 `glDeleteSync` 删除 producer fence，再发出采样 UI 纹理的 draw。
3. 最后一次采样后创建 consumer fence：`GLsync release = glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0); glFlush();`。
4. 在 UI 后端线程/current context 调用 `neoGpuOpenGLReleaseFrame(view, frame.serial, (uint64_t)release, &error)`。后端用 `glWaitSync` 等待 GPU 消费，并删除 consumer fence。先完成这次归还，再查询下一次 lease。
5. 还有任何 consumer fence 未归还时，下一次上传返回错误，不会冒险覆盖纹理。正常渲染不调用 `glFinish`、`glClientWaitSync` 或 `glReadPixels`。

返回纹理的原点按 GL 纹理上传坐标解释，游戏应使用其 UI 采样器所需的 UV 方向。RGBA8 内部存储接收 BGRA 上传字节；输出是预乘 alpha，游戏混合通常采用 `ONE, ONE_MINUS_SRC_ALPHA`，不要再次预乘。

## Vulkan 1.2+

`NeoVulkanConfig` 借用游戏的 `VkInstance`、`VkPhysicalDevice`、`VkDevice`、`VkQueue` 和 `get_instance_proc_addr`。device 必须启用 `timelineSemaphore`；queue family 必须支持 transfer。后端不拥有、不销毁游戏 device/queue，只创建自己的 command pool、图像、staging 和 timeline semaphore。

**消费 queue 必须属于 `queue_family_index` 同一个 family**（可以是另一个 `VkQueue`）。此最小实现不执行跨 family QFOT；若游戏消费在不同 family，必须由接入方增加成对 release/acquire ownership barrier，而不是直接使用这些图像。所有对 queue 的提交，包括游戏自己的提交，必须遵守 Vulkan 外部同步规则。消费提交必须按 lease 查询顺序进入**同一个 VkQueue**，不要把不同 lease 分发给多个消费 queue。

每次包含 UI 采样的游戏提交（包括静态帧）：

1. 先调用 `neoGpuGetViewFrame`，取得本次独立 lease。游戏在消费提交里 wait `frame.synchronization` 的 `frame.wait_value`。等待 stage 必须覆盖实际采样阶段（例如 fragment shader 或 compute shader），再采样 `frame.image_view`。图像保持 `VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL`。
2. 在**该次最后一个实际采样的提交**里 signal 同一 timeline semaphore 的 `frame.release_value`。下一次 UI 提交等待最近一个 lease 的 release，防止写入仍被采样的图像。
3. 第一次上传 signal=1；随后每次消费 lease 的 release=2、3……，下一次上传等待最近的 release 后 signal=4，依此类推。即使 `serial` 没变，每次查询也得到新的 release 值，不能重复 signal，也不能取得 lease 后跳过 signal。
4. staging 有 3 个 slot，通过 fence 非阻塞查询；都未完成时该次 render 报错并保留旧帧。设备丢失或提交失败后应重建后端，不能在错误状态下继续使用旧资源。

Vulkan 上传后的 barrier 使 image 可供 shader read；宿主必须按上述 semaphore stage 覆盖实际 consumer，且处理自己的 render pass/descriptor 生命周期。不要在 UI 写入期间改变图像 layout 或销毁 descriptor 所引用的 image view。

## 与 DX12 / 外部 GPUDriver 的关系

`dx12` 启用现有 `wgpu` DX12 与官方 `ULGPUDriver` callback 实现；旧 `gpu` 是它的兼容别名。默认 feature 不启用这些 GPU 后端。使用 `neoGpuUseOpenGL`/`neoGpuUseVulkan` 后，accelerated View 走原生共享帧路径；`neoGpuDriverUseWgpu` 切回 DX12；后注册的外部 `ULGPUDriver` 也会使原生选择失效。禁用接口为 `neoGpuDriverDisable`，旧名 `neoGpuDriverDisableWgpu` 保留。

此处没有跨 API 导入游戏 framebuffer，也不承诺不同物理 GPU 之间共享。GL↔Vulkan/DX12 跨 API 共享需要额外的 external memory/semaphore 与格式/驱动支持，不属于这个同 API、同设备接口。
