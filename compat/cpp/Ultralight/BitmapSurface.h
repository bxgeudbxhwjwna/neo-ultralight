#pragma once

#include <Ultralight/platform/Surface.h>

namespace ultralight {

inline BitmapSurface::BitmapSurface(uint32_t width, uint32_t height)
    : detail::CSurface(nullptr) {
  bitmap_ = Bitmap::Create(width, height, BitmapFormat::BGRA8_UNORM_SRGB);
  set_dirty_bounds({0, 0, static_cast<int>(width), static_cast<int>(height)});
}

inline RefPtr<Bitmap> BitmapSurface::bitmap() {
  if (native_handle()) {
    // A View owns and mutates its bitmap. Return a fresh snapshot on every
    // read so a previously retained Java Bitmap is not invalidated and later
    // reads do not keep returning the first rendered frame.
    auto borrowed = ulBitmapSurfaceGetBitmap(native_handle());
    auto copy = borrowed ? ulCreateBitmapFromCopy(borrowed) : nullptr;
    return copy ? RefPtr<Bitmap>(new detail::CBitmap(copy)) : nullptr;
  }
  return bitmap_;
}

} // namespace ultralight
