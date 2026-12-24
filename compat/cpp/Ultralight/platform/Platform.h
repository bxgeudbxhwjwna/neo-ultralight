#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/platform/Config.h>
#include <Ultralight/CAPI/CAPI_String.h>
#include <Ultralight/CAPI/CAPI_Types.h>
#include <Ultralight/platform/GPUDriver.h>

#include <cstddef>
#include <vector>

namespace ultralight {

class GPUDriver;
class FontLoader;
class FileSystem;
class Clipboard;
class SurfaceFactory;
class ThreadFactory;

extern "C" {
typedef void (*ULLoggerLogMessageCallback)(void*, ULLogLevel, ULString);
ULExport void ulPlatformSetLogger(ULLoggerLogMessageCallback callback, void* user_data);
ULExport void ulPlatformUsePlatformFontLoader(void);
ULExport void ulPlatformUseDefaultFontLoader(void);
}

class UL_CPP_EXPORT Platform {
public:
  static Platform& instance() {
    static Platform platform;
    return platform;
  }
  virtual ~Platform() {
    set_logger(nullptr);
  }

  virtual void set_config(const Config& config) {
    config_ = config;
    detail::ApplyConfig(config_, native_config_.get());
  }
  virtual const Config& config() const { return config_; }
  virtual void set_logger(Logger* logger) {
    logger_ = logger;
    ulPlatformSetLogger(logger ? &Platform::LogMessageThunk : nullptr, logger);
  }
  virtual Logger* logger() const { return logger_; }
  virtual void set_gpu_driver(GPUDriver* gpu_driver) {
    ULGPUDriver driver{};
    if (gpu_driver) {
      driver.begin_synchronize = &BeginSynchronizeThunk;
      driver.end_synchronize = &EndSynchronizeThunk;
      driver.next_texture_id = &NextTextureIdThunk;
      driver.create_texture = &CreateTextureThunk;
      driver.update_texture = &UpdateTextureThunk;
      driver.destroy_texture = &DestroyTextureThunk;
      driver.next_render_buffer_id = &NextRenderBufferIdThunk;
      driver.create_render_buffer = &CreateRenderBufferThunk;
      driver.destroy_render_buffer = &DestroyRenderBufferThunk;
      driver.next_geometry_id = &NextGeometryIdThunk;
      driver.create_geometry = &CreateGeometryThunk;
      driver.update_geometry = &UpdateGeometryThunk;
      driver.destroy_geometry = &DestroyGeometryThunk;
      driver.update_command_list = &UpdateCommandListThunk;
      driver.get_device_caps = &GetDeviceCapsThunk;
    }
    // Rust retires the old driver's resources inside this call. Keep its C++
    // wrapper installed until all old Destroy* callbacks have completed.
    ulPlatformSetGPUDriver(driver);
    gpu_driver_ = gpu_driver;
  }
  virtual GPUDriver* gpu_driver() const { return gpu_driver_; }
  virtual void set_font_loader(FontLoader* font_loader) {
    font_loader_ = font_loader;
    if (font_loader)
      ulPlatformUsePlatformFontLoader();
    else
      ulPlatformUseDefaultFontLoader();
  }
  virtual FontLoader* font_loader() const { return font_loader_; }
  virtual void set_file_system(FileSystem* file_system) { file_system_ = file_system; }
  virtual FileSystem* file_system() const { return file_system_; }
  virtual void set_clipboard(Clipboard* clipboard) { clipboard_ = clipboard; }
  virtual Clipboard* clipboard() const { return clipboard_; }
  virtual void set_surface_factory(SurfaceFactory* surface_factory) {
    surface_factory_ = surface_factory;
  }
  virtual SurfaceFactory* surface_factory() const { return surface_factory_; }
  virtual void set_thread_factory(ThreadFactory* thread_factory) { thread_factory_ = thread_factory; }
  virtual ThreadFactory* thread_factory() const { return thread_factory_; }

  ULConfig native_config() const { return native_config_.get(); }

private:
  Platform() = default;

  static void BeginSynchronizeThunk() { instance().gpu_driver_->BeginSynchronize(); }
  static void EndSynchronizeThunk() { instance().gpu_driver_->EndSynchronize(); }
  static uint32_t NextTextureIdThunk() { return instance().gpu_driver_->NextTextureId(); }
  static void CreateTextureThunk(uint32_t id, ULBitmap bitmap, uint32_t flags) {
    // The C callback only lends its bitmap for this call. Java may retain its
    // wrapper until GC, so transfer a deep copy with one independent owner.
    auto copy = ulCreateBitmapFromCopy(bitmap);
    instance().gpu_driver_->CreateTexture(
        id, copy ? RefPtr<Bitmap>(new detail::CBitmap(copy)) : nullptr, flags);
  }
  static void UpdateTextureThunk(uint32_t id, ULBitmap bitmap, ULIntRect dirty) {
    auto copy = ulCreateBitmapFromCopy(bitmap);
    instance().gpu_driver_->UpdateTexture(
        id, copy ? RefPtr<Bitmap>(new detail::CBitmap(copy)) : nullptr,
        IntRect(dirty.left, dirty.top, dirty.right, dirty.bottom));
  }
  static void DestroyTextureThunk(uint32_t id) { instance().gpu_driver_->DestroyTexture(id); }
  static uint32_t NextRenderBufferIdThunk() {
    return instance().gpu_driver_->NextRenderBufferId();
  }
  static void CreateRenderBufferThunk(uint32_t id, ULRenderBuffer buffer) {
    RenderBuffer cpp{};
    cpp.texture_id = buffer.texture_id;
    cpp.width = buffer.width;
    cpp.height = buffer.height;
    cpp.has_stencil_buffer = buffer.has_stencil_buffer;
    cpp.has_depth_buffer = buffer.has_depth_buffer;
    instance().gpu_driver_->CreateRenderBuffer(id, cpp);
  }
  static void DestroyRenderBufferThunk(uint32_t id) {
    instance().gpu_driver_->DestroyRenderBuffer(id);
  }
  static uint32_t NextGeometryIdThunk() { return instance().gpu_driver_->NextGeometryId(); }
  static void CreateGeometryThunk(uint32_t id, ULVertexBuffer vertices,
                                  ULIndexBuffer indices) {
    VertexBuffer cpp_vertices{static_cast<VertexBufferFormat>(vertices.format),
                              vertices.size, vertices.data};
    IndexBuffer cpp_indices{indices.size, indices.data};
    instance().gpu_driver_->CreateGeometry(id, cpp_vertices, cpp_indices);
  }
  static void UpdateGeometryThunk(uint32_t id, ULVertexBuffer vertices,
                                  ULIndexBuffer indices) {
    VertexBuffer cpp_vertices{static_cast<VertexBufferFormat>(vertices.format),
                              vertices.size, vertices.data};
    IndexBuffer cpp_indices{indices.size, indices.data};
    instance().gpu_driver_->UpdateGeometry(id, cpp_vertices, cpp_indices);
  }
  static void DestroyGeometryThunk(uint32_t id) { instance().gpu_driver_->DestroyGeometry(id); }
  static void UpdateCommandListThunk(ULCommandList list) {
    if (list.size && !list.commands)
      return;
    std::vector<Command> storage;
    storage.reserve(list.size);
    for (uint32_t i = 0; i < list.size; ++i) {
      const auto& source = list.commands[i];
      Command command{};
      command.command_type = static_cast<CommandType>(source.command_type);
      const auto& state = source.gpu_state;
      command.gpu_state.viewport_width = state.viewport_width;
      command.gpu_state.viewport_height = state.viewport_height;
      for (unsigned j = 0; j < 16; ++j)
        command.gpu_state.transform.data[j] = state.transform.data[j];
      command.gpu_state.enable_texturing = state.enable_texturing;
      command.gpu_state.enable_blend = state.enable_blend;
      command.gpu_state.blend_src_factor = static_cast<BlendFactor>(state.blend_src_factor);
      command.gpu_state.blend_dst_factor = static_cast<BlendFactor>(state.blend_dst_factor);
      command.gpu_state.blend_equation = static_cast<BlendEquation>(state.blend_equation);
      command.gpu_state.shader_type = static_cast<ShaderType>(state.shader_type);
      command.gpu_state.render_buffer_id = state.render_buffer_id;
      command.gpu_state.texture_1_id = state.texture_1_id;
      command.gpu_state.texture_2_id = state.texture_2_id;
      command.gpu_state.texture_3_id = state.texture_3_id;
      command.gpu_state.texture_4_id = state.texture_4_id;
      for (unsigned j = 0; j < 8; ++j) {
        command.gpu_state.uniform_integer[j] = state.uniform_integer[j];
        command.gpu_state.uniform_scalar[j] = state.uniform_scalar[j];
        command.gpu_state.uniform_vector[j] = {
            state.uniform_vector[j].value[0], state.uniform_vector[j].value[1],
            state.uniform_vector[j].value[2], state.uniform_vector[j].value[3]};
      }
      command.gpu_state.clip_size = state.clip_size;
      for (unsigned j = 0; j < 8; ++j) {
        for (unsigned k = 0; k < 16; ++k)
          command.gpu_state.clip[j].data[k] = state.clip[j].data[k];
      }
      command.gpu_state.enable_scissor = state.enable_scissor;
      command.gpu_state.scissor_rect = {state.scissor_rect.left, state.scissor_rect.top,
                                        state.scissor_rect.right, state.scissor_rect.bottom};
      command.geometry_id = source.geometry_id;
      command.indices_count = source.indices_count;
      command.indices_offset = source.indices_offset;
      storage.push_back(command);
    }
    CommandList cpp{list.size, storage.data()};
    instance().gpu_driver_->UpdateCommandList(cpp);
  }
  static void GetDeviceCapsThunk(ULGPUDeviceCaps* caps) {
    if (!caps)
      return;
    GPUDeviceCaps cpp{};
    instance().gpu_driver_->GetDeviceCaps(cpp);
    *caps = detail::ToC(cpp);
  }

  static void LogMessageThunk(void* user_data, ULLogLevel level, ULString message) {
    static_cast<Logger*>(user_data)->LogMessage(
        static_cast<LogLevel>(level), detail::FromBorrowedString(message));
  }

  Config config_;
  detail::CConfigHandle native_config_;
  Logger* logger_ = nullptr;
  GPUDriver* gpu_driver_ = nullptr;
  FontLoader* font_loader_ = nullptr;
  FileSystem* file_system_ = nullptr;
  Clipboard* clipboard_ = nullptr;
  SurfaceFactory* surface_factory_ = nullptr;
  ThreadFactory* thread_factory_ = nullptr;
};

} // namespace ultralight
