#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/Geometry.h>
#include <Ultralight/Matrix.h>
#include <Ultralight/Bitmap.h>
#include <Ultralight/CAPI/CAPI_GPUDriver.h>

#include <cstdint>
#include <vector>

namespace ultralight {

/* The C++ GPU ABI is packed even though the corresponding C ABI is not. */
#pragma pack(push, 1)
struct UL_CPP_EXPORT RenderBuffer {
  uint32_t texture_id;
  uint32_t width;
  uint32_t height;
  bool has_stencil_buffer;
  bool has_depth_buffer;
};
struct Vertex_2f_4ub_2f {
  float pos[2];
  unsigned char color[4];
  float obj[2];
};
struct Vertex_2f_4ub_2f_2f_28f {
  float pos[2];
  unsigned char color[4];
  float tex[2];
  float obj[2];
  float data0[4], data1[4], data2[4], data3[4], data4[4], data5[4], data6[4];
};
struct Vertex_2f_2ui {
  float pos[2];
  uint32_t header_addr;
  uint32_t path_slot;
};
enum class VertexBufferFormat : uint8_t { _2f_4ub_2f, _2f_4ub_2f_2f_28f, _2f_2ui };
struct UL_CPP_EXPORT VertexBuffer {
  VertexBufferFormat format;
  uint32_t size;
  uint8_t* data;
};
typedef uint32_t IndexType;
struct UL_CPP_EXPORT IndexBuffer {
  uint32_t size;
  uint8_t* data;
};
enum class ShaderType : uint8_t {
  Fill,
  FillPath,
  FilterBasic,
  FilterBlur,
  FilterDropShadow,
  FillPhoton,
  FillPhotonGrid,
};
enum class BlendFactor : uint8_t {
  Zero,
  One,
  SrcColor,
  InvSrcColor,
  SrcAlpha,
  InvSrcAlpha,
  DestColor,
  InvDestColor,
  DestAlpha,
  InvDestAlpha,
  SrcAlphaSaturate,
};
enum class BlendEquation : uint8_t { Add, Subtract, RevSubtract, Min, Max };
struct UL_CPP_EXPORT GPUState {
  uint32_t viewport_width;
  uint32_t viewport_height;
  Matrix4x4 transform;
  bool enable_texturing;
  bool enable_blend;
  BlendFactor blend_src_factor;
  BlendFactor blend_dst_factor;
  BlendEquation blend_equation;
  ShaderType shader_type;
  uint32_t render_buffer_id;
  uint32_t texture_1_id;
  uint32_t texture_2_id;
  uint32_t texture_3_id;
  uint32_t texture_4_id;
  int32_t uniform_integer[8];
  float uniform_scalar[8];
  vec4 uniform_vector[8];
  uint8_t clip_size;
  Matrix4x4 clip[8];
  bool enable_scissor;
  IntRect scissor_rect;
};
enum class CommandType : uint8_t { ClearRenderBuffer, DrawGeometry, Flush };
struct UL_CPP_EXPORT Command {
  CommandType command_type;
  GPUState gpu_state;
  uint32_t geometry_id;
  uint32_t indices_count;
  uint32_t indices_offset;
};
struct UL_CPP_EXPORT CommandList {
  uint32_t size;
  Command* commands;
};
#pragma pack(pop)

enum GPUCompressedFormat : uint32_t {
  kGPUCompressedFormat_BC1_BC3 = 1 << 0,
  kGPUCompressedFormat_BC7 = 1 << 1,
};
struct GPUDeviceCaps {
  uint32_t compressed_formats;
  uint32_t supports_msaa;
  uint32_t max_texture_dimension;
  uint32_t max_msaa_samples;
  uint32_t max_geometry_size;
  uint32_t supports_partial_redraw;
};
enum GPUTextureFlags : uint32_t {
  kGPUTextureFlag_RenderTarget = 1 << 0,
  kGPUTextureFlag_Antialiased = 1 << 1,
  kGPUTextureFlag_Immutable = 1 << 2,
};

namespace detail {

/* These conversions deliberately copy every field. Never reinterpret a packed
 * C++ GPU object as its naturally-aligned C counterpart. Buffer payload pointers
 * keep the SDK's callback-scoped ownership; command arrays are copied into the
 * caller-provided storage. */
inline ULRenderBuffer ToC(const RenderBuffer& buffer) {
  ULRenderBuffer result{};
  result.texture_id = buffer.texture_id;
  result.width = buffer.width;
  result.height = buffer.height;
  result.has_stencil_buffer = buffer.has_stencil_buffer;
  result.has_depth_buffer = buffer.has_depth_buffer;
  return result;
}

inline ULVertexBuffer ToC(const VertexBuffer& buffer) {
  ULVertexBuffer result{};
  result.format = static_cast<ULVertexBufferFormat>(buffer.format);
  result.size = buffer.size;
  result.data = buffer.data;
  return result;
}

inline ULIndexBuffer ToC(const IndexBuffer& buffer) {
  ULIndexBuffer result{};
  result.size = buffer.size;
  result.data = buffer.data;
  return result;
}

inline ULGPUState ToC(const GPUState& state) {
  ULGPUState result{};
  result.viewport_width = state.viewport_width;
  result.viewport_height = state.viewport_height;
  for (unsigned int i = 0; i < 16; ++i)
    result.transform.data[i] = state.transform.data[i];
  result.enable_texturing = state.enable_texturing;
  result.enable_blend = state.enable_blend;
  result.blend_src_factor = static_cast<unsigned char>(state.blend_src_factor);
  result.blend_dst_factor = static_cast<unsigned char>(state.blend_dst_factor);
  result.blend_equation = static_cast<unsigned char>(state.blend_equation);
  result.shader_type = static_cast<unsigned char>(state.shader_type);
  result.render_buffer_id = state.render_buffer_id;
  result.texture_1_id = state.texture_1_id;
  result.texture_2_id = state.texture_2_id;
  result.texture_3_id = state.texture_3_id;
  result.texture_4_id = state.texture_4_id;
  for (unsigned int i = 0; i < 8; ++i) {
    result.uniform_integer[i] = state.uniform_integer[i];
    result.uniform_scalar[i] = state.uniform_scalar[i];
    result.uniform_vector[i].value[0] = state.uniform_vector[i].x;
    result.uniform_vector[i].value[1] = state.uniform_vector[i].y;
    result.uniform_vector[i].value[2] = state.uniform_vector[i].z;
    result.uniform_vector[i].value[3] = state.uniform_vector[i].w;
  }
  result.clip_size = state.clip_size;
  for (unsigned int i = 0; i < 8; ++i) {
    for (unsigned int j = 0; j < 16; ++j)
      result.clip[i].data[j] = state.clip[i].data[j];
  }
  result.enable_scissor = state.enable_scissor;
  result.scissor_rect.left = state.scissor_rect.left;
  result.scissor_rect.top = state.scissor_rect.top;
  result.scissor_rect.right = state.scissor_rect.right;
  result.scissor_rect.bottom = state.scissor_rect.bottom;
  return result;
}

inline ULCommand ToC(const Command& command) {
  ULCommand result{};
  result.command_type = static_cast<unsigned char>(command.command_type);
  result.gpu_state = ToC(command.gpu_state);
  result.geometry_id = command.geometry_id;
  result.indices_count = command.indices_count;
  result.indices_offset = command.indices_offset;
  return result;
}

inline ULCommandList ToC(const CommandList& source, std::vector<ULCommand>& storage) {
  storage.clear();
  storage.reserve(source.size);
  for (uint32_t i = 0; i < source.size; ++i)
    storage.push_back(ToC(source.commands[i]));
  ULCommandList result{};
  result.size = source.size;
  result.commands = storage.data();
  return result;
}

inline ULGPUDeviceCaps ToC(const GPUDeviceCaps& caps) {
  ULGPUDeviceCaps result{};
  result.compressed_formats = caps.compressed_formats;
  result.supports_msaa = caps.supports_msaa;
  result.max_texture_dimension = caps.max_texture_dimension;
  result.max_msaa_samples = caps.max_msaa_samples;
  result.max_geometry_size = caps.max_geometry_size;
  result.supports_partial_redraw = caps.supports_partial_redraw;
  return result;
}

} // namespace detail

class UL_CPP_EXPORT GPUDriver {
public:
  virtual ~GPUDriver() = default;
  virtual void BeginSynchronize() = 0;
  virtual void EndSynchronize() = 0;
  virtual uint32_t NextTextureId() = 0;
  virtual void CreateTexture(uint32_t texture_id, RefPtr<Bitmap> bitmap, uint32_t flags) = 0;
  virtual void UpdateTexture(uint32_t texture_id, RefPtr<Bitmap> bitmap,
                             const IntRect& dirty_rect) = 0;
  virtual void DestroyTexture(uint32_t texture_id) = 0;
  virtual uint32_t NextRenderBufferId() = 0;
  virtual void CreateRenderBuffer(uint32_t render_buffer_id, const RenderBuffer& buffer) = 0;
  virtual void DestroyRenderBuffer(uint32_t render_buffer_id) = 0;
  virtual uint32_t NextGeometryId() = 0;
  virtual void CreateGeometry(uint32_t geometry_id, const VertexBuffer& vertices,
                              const IndexBuffer& indices) = 0;
  virtual void UpdateGeometry(uint32_t geometry_id, const VertexBuffer& vertices,
                              const IndexBuffer& indices) = 0;
  virtual void DestroyGeometry(uint32_t geometry_id) = 0;
  virtual void UpdateCommandList(const CommandList& list) = 0;
  virtual void GetDeviceCaps(GPUDeviceCaps&) {}
};

} // namespace ultralight
