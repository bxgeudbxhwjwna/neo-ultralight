#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/Geometry.h>
#include <Ultralight/Bitmap.h>
#include <Ultralight/CAPI/CAPI_Surface.h>

#include <algorithm>
#include <cstddef>
#include <cstdint>

namespace ultralight {

namespace detail {
class CSurface;
}

class UL_CPP_EXPORT Surface {
public:
  virtual ~Surface() = default;

  virtual uint32_t width() const = 0;
  virtual uint32_t height() const = 0;
  virtual uint32_t row_bytes() const = 0;
  virtual size_t size() const = 0;
  virtual void* LockPixels() = 0;
  virtual void UnlockPixels() = 0;
  virtual void Resize(uint32_t width, uint32_t height) = 0;
  virtual bool Scroll(const IntRect& rect, int dx, int dy) = 0;

  static void ShiftPixels(void* pixels, uint32_t row_bytes, const IntRect& rect,
                          int dx, int dy) {
    ulSurfaceShiftPixels(pixels, row_bytes,
                         {rect.left, rect.top, rect.right, rect.bottom}, dx, dy);
  }

  virtual void set_dirty_bounds(const IntRect& bounds) {
    dirty_rect_count_ = bounds.is_empty() ? 0 : 1;
    if (dirty_rect_count_)
      dirty_rects_[0] = bounds;
  }
  virtual IntRect dirty_bounds() const {
    IntRect result;
    for (uint32_t i = 0; i < dirty_rect_count_; ++i)
      result = result.unite(dirty_rects_[i]);
    return result;
  }
  virtual void ClearDirtyBounds() { dirty_rect_count_ = 0; }

  static constexpr uint32_t kMaxDirtyRects = 8;
  uint32_t dirty_rect_count() const { return dirty_rect_count_; }
  IntRect dirty_rect(uint32_t index) const {
    return index < dirty_rect_count_ ? dirty_rects_[index] : IntRect{};
  }

  // Non-null for surfaces returned by View::surface(). User Surface
  // implementations have no native handle and return nullptr.
  virtual ULSurface native_handle() const { return nullptr; }

protected:
  Surface() = default;
  IntRect dirty_rects_[kMaxDirtyRects]{};
  uint32_t dirty_rect_count_ = 0;
};

class UL_CPP_EXPORT SurfaceFactory {
public:
  virtual ~SurfaceFactory() = default;
  virtual Surface* CreateSurface(uint32_t width, uint32_t height) = 0;
  virtual void DestroySurface(Surface* surface) = 0;
};

namespace detail {

class CSurface : public Surface {
public:
  explicit CSurface(ULSurface surface) : surface_(surface) {
    if (surface_)
      set_dirty_bounds(FromC(ulSurfaceGetDirtyBounds(surface_)));
  }
  ~CSurface() override = default; // The owning View destroys its surface.
  uint32_t width() const override { return ulSurfaceGetWidth(surface_); }
  uint32_t height() const override { return ulSurfaceGetHeight(surface_); }
  uint32_t row_bytes() const override { return ulSurfaceGetRowBytes(surface_); }
  size_t size() const override { return ulSurfaceGetSize(surface_); }
  void* LockPixels() override { return ulSurfaceLockPixels(surface_); }
  void UnlockPixels() override { ulSurfaceUnlockPixels(surface_); }
  void Resize(uint32_t width, uint32_t height) override { ulSurfaceResize(surface_, width, height); }
  bool Scroll(const IntRect& rect, int dx, int dy) override {
    return ulSurfaceScroll(surface_, {rect.left, rect.top, rect.right, rect.bottom}, dx, dy);
  }
  void set_dirty_bounds(const IntRect& bounds) override {
    Surface::set_dirty_bounds(bounds);
    ulSurfaceSetDirtyBounds(surface_, {bounds.left, bounds.top, bounds.right, bounds.bottom});
  }
  IntRect dirty_bounds() const override { return FromC(ulSurfaceGetDirtyBounds(surface_)); }
  void ClearDirtyBounds() override {
    Surface::ClearDirtyBounds();
    ulSurfaceClearDirtyBounds(surface_);
  }
  ULSurface native_handle() const override { return surface_; }
protected:
  ULSurface surface_;
};

} // namespace detail

class UL_CPP_EXPORT BitmapSurface : public detail::CSurface {
public:
  BitmapSurface(uint32_t width, uint32_t height);
  ~BitmapSurface() override = default;
  RefPtr<Bitmap> bitmap();

public:
  BitmapSurface(ULSurface surface, bool) : detail::CSurface(surface) {}
  RefPtr<Bitmap> bitmap_;
  friend class BitmapSurfaceFactory;
  friend class detail::CSurface;
};

class UL_CPP_EXPORT BitmapSurfaceFactory : public SurfaceFactory {
public:
  Surface* CreateSurface(uint32_t width, uint32_t height) override {
    return new BitmapSurface(width, height);
  }
  void DestroySurface(Surface* surface) override { delete surface; }
};

inline SurfaceFactory* GetBitmapSurfaceFactory() {
  static BitmapSurfaceFactory factory;
  return &factory;
}

} // namespace ultralight

#include <Ultralight/BitmapSurface.h>
