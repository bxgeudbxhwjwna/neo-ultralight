#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/Bitmap.h>
#include <Ultralight/Geometry.h>

namespace ultralight {

#pragma pack(push, 1)
struct UL_CPP_EXPORT RenderTarget {
  bool is_empty = true;
  uint32_t width = 0;
  uint32_t height = 0;
  uint32_t texture_id = 0;
  uint32_t texture_width = 0;
  uint32_t texture_height = 0;
  BitmapFormat texture_format = BitmapFormat::BGRA8_UNORM_SRGB;
  Rect uv_coords = {0.0f, 0.0f, 1.0f, 1.0f};
  uint32_t render_buffer_id = 0;

  RenderTarget() = default;
  explicit RenderTarget(const ULRenderTarget& value)
      : is_empty(value.is_empty), width(value.width), height(value.height),
        texture_id(value.texture_id), texture_width(value.texture_width),
        texture_height(value.texture_height),
        texture_format(static_cast<BitmapFormat>(value.texture_format)),
        uv_coords(value.uv_coords.left, value.uv_coords.top,
                  value.uv_coords.right, value.uv_coords.bottom),
        render_buffer_id(value.render_buffer_id) {}
};
#pragma pack(pop)

} // namespace ultralight
