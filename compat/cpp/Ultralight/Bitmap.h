#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/RefPtr.h>
#include <Ultralight/Geometry.h>
#include <Ultralight/Buffer.h>
#include <Ultralight/CAPI/CAPI_Bitmap.h>
#include <Ultralight/CAPI/CAPI_String.h>
#include <Ultralight/detail/CHandle.h>

#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstring>

namespace ultralight {

enum class BitmapFormat : uint8_t {
  A8_UNORM,
  BGRA8_UNORM_SRGB,
  RG8_UNORM,
  BC1_UNORM,
  BC2_UNORM,
  BC3_UNORM,
  BC7_UNORM,
  RGBA16F,
  RGBA16UI,
  RGBA32F,
};

#define GetBytesPerPixel(x) ((x) == ultralight::BitmapFormat::A8_UNORM ? 1 \
  : (x) == ultralight::BitmapFormat::RG8_UNORM ? 2 \
  : (x) == ultralight::BitmapFormat::RGBA16F ? 8 \
  : (x) == ultralight::BitmapFormat::RGBA16UI ? 8 \
  : (x) == ultralight::BitmapFormat::RGBA32F ? 16 : 4)

struct BitmapFormatInfo {
  uint32_t block_width;
  uint32_t block_height;
  uint32_t block_bytes;
};

inline BitmapFormatInfo GetBitmapFormatInfo(BitmapFormat format) {
  auto value = ulGetBitmapFormatInfo(static_cast<ULBitmapFormat>(format));
  return {value.block_width, value.block_height, value.block_bytes};
}

inline bool IsCompressedFormat(BitmapFormat format) {
  return ulIsCompressedFormat(static_cast<ULBitmapFormat>(format));
}

template<typename T>
class LockedPixels;

typedef void (*DestroyBitmapCallback)(void* user_data, void* data);

namespace detail {
class CBitmap;
}

class UL_CPP_EXPORT Bitmap {
public:
  static constexpr uint32_t MaxDimension = 16384;

  static RefPtr<Bitmap> Create();
  static RefPtr<Bitmap> Create(uint32_t width, uint32_t height, BitmapFormat format);
  static RefPtr<Bitmap> Create(uint32_t width, uint32_t height, BitmapFormat format,
                               uint32_t alignment);
  static RefPtr<Bitmap> Create(uint32_t width, uint32_t height, BitmapFormat format,
                               uint32_t row_bytes, const void* pixels, size_t size,
                               bool should_copy = true);
  static RefPtr<Bitmap> Create(uint32_t width, uint32_t height, BitmapFormat format,
                               uint32_t row_bytes, const void* pixels, size_t size,
                               void* user_data, DestroyBitmapCallback destruction_callback);
  static RefPtr<Bitmap> Create(const Bitmap& bitmap);

  virtual ~Bitmap() = default;
  virtual void AddRef() = 0;
  virtual void Release() = 0;

  virtual uint32_t width() const = 0;
  virtual uint32_t height() const = 0;
  virtual IntRect bounds() const = 0;
  virtual BitmapFormat format() const = 0;
  virtual uint32_t bpp() const = 0;
  virtual uint32_t row_bytes() const = 0;
  virtual size_t size() const = 0;
  virtual bool owns_pixels() const = 0;
  virtual LockedPixels<RefPtr<Bitmap>> LockPixelsSafe() const;
  virtual void* LockPixels() = 0;
  virtual void UnlockPixels() = 0;
  virtual const void* LockPixels() const = 0;
  virtual void UnlockPixels() const = 0;
  virtual void* raw_pixels() = 0;
  virtual bool IsEmpty() const = 0;
  virtual void Erase() = 0;
  virtual void Set(RefPtr<Bitmap> bitmap) = 0;
  virtual bool DrawBitmap(IntRect src_rect, IntRect dest_rect, RefPtr<Bitmap> src,
                          bool pad_repeat) = 0;
  virtual RefPtr<Buffer> EncodePNG(bool convert_to_rgba = true,
                                   bool convert_to_straight_alpha = true) const = 0;
  virtual bool WritePNG(const char* path, bool convert_to_rgba = true,
                        bool convert_to_straight_alpha = true) const = 0;
  virtual bool Resample(RefPtr<Bitmap> destination, bool high_quality) = 0;
  virtual void SwapRedBlueChannels() = 0;
  virtual void ConvertToStraightAlpha() = 0;
  virtual void ConvertToPremultipliedAlpha() = 0;
  virtual bool is_compressed() const = 0;

  ULBitmap native_handle() const { return handle_; }

protected:
  explicit Bitmap(ULBitmap handle = nullptr) : handle_(handle) {}
  ULBitmap handle_;
};

namespace detail {


class CBuffer final : public Buffer {
public:
  // Takes ownership of the C handle, just like RefPtr::AdoptRef.
  explicit CBuffer(ULBuffer handle) : handle_(handle) {}
  ~CBuffer() override { ulDestroyBuffer(handle_); }
  void AddRef() override { references_.fetch_add(1, std::memory_order_relaxed); }
  void Release() override {
    if (references_.fetch_sub(1, std::memory_order_acq_rel) == 1)
      delete this;
  }
  void* data() override { return ulBufferGetData(handle_); }
  size_t size() const override { return ulBufferGetSize(handle_); }
  bool owns_data() const override { return true; }
  void Clear() override { ulBufferClear(handle_); }
private:
  ULBuffer handle_;
  std::atomic<unsigned> references_{0};
};

// The local C ABI does not expose an external-pixel callback. Keep the exact
// public overload by owning the caller's pixel buffer and creating a C bitmap
// copy; destruction_callback is run when this wrapper dies.
class CallbackBitmap final : public ultralight::Bitmap {
public:
  CallbackBitmap(ULBitmap handle, void* pixels, void* user_data,
                 DestroyBitmapCallback callback)
      : Bitmap(handle), pixels_(pixels), user_data_(user_data), callback_(callback) {}
  ~CallbackBitmap() override {
    ulDestroyBitmap(handle_);
    if (callback_)
      callback_(user_data_, pixels_);
  }
  void AddRef() override { references_.fetch_add(1, std::memory_order_relaxed); }
  void Release() override {
    if (references_.fetch_sub(1, std::memory_order_acq_rel) == 1)
      delete this;
  }
  uint32_t width() const override { return ulBitmapGetWidth(handle_); }
  uint32_t height() const override { return ulBitmapGetHeight(handle_); }
  IntRect bounds() const override { return FromC(ulBitmapGetBounds(handle_)); }
  BitmapFormat format() const override { return static_cast<BitmapFormat>(ulBitmapGetFormat(handle_)); }
  uint32_t bpp() const override { return ulBitmapGetBpp(handle_); }
  uint32_t row_bytes() const override { return ulBitmapGetRowBytes(handle_); }
  size_t size() const override { return ulBitmapGetSize(handle_); }
  bool owns_pixels() const override { return ulBitmapOwnsPixels(handle_); }
  void* LockPixels() override { return ulBitmapLockPixels(handle_); }
  void UnlockPixels() override { ulBitmapUnlockPixels(handle_); }
  const void* LockPixels() const override { return ulBitmapLockPixels(handle_); }
  void UnlockPixels() const override { ulBitmapUnlockPixels(handle_); }
  void* raw_pixels() override { return ulBitmapRawPixels(handle_); }
  bool IsEmpty() const override { return ulBitmapIsEmpty(handle_); }
  void Erase() override { ulBitmapErase(handle_); }
  void Set(RefPtr<Bitmap> bitmap) override {
    ulBitmapSet(handle_, bitmap ? bitmap->native_handle() : nullptr);
  }
  bool DrawBitmap(IntRect src_rect, IntRect dest_rect, RefPtr<Bitmap> src,
                  bool pad_repeat) override {
    return ulBitmapDrawBitmap(handle_, ToC(src_rect), ToC(dest_rect),
                              src ? src->native_handle() : nullptr, pad_repeat);
  }
  RefPtr<Buffer> EncodePNG(bool rgba, bool straight) const override {
    auto handle = ulBitmapEncodePNGEx(handle_, rgba, straight);
    return handle ? RefPtr<Buffer>(new CBuffer(handle)) : nullptr;
  }
  bool WritePNG(const char* path, bool rgba, bool straight) const override {
    return ulBitmapWritePNGEx(handle_, path, rgba, straight);
  }
  bool Resample(RefPtr<Bitmap> destination, bool high_quality) override {
    return destination && ulBitmapResample(handle_, destination->native_handle(), high_quality);
  }
  void SwapRedBlueChannels() override { ulBitmapSwapRedBlueChannels(handle_); }
  void ConvertToStraightAlpha() override { ulBitmapConvertToStraightAlpha(handle_); }
  void ConvertToPremultipliedAlpha() override { ulBitmapConvertToPremultipliedAlpha(handle_); }
  bool is_compressed() const override { return ulBitmapIsCompressed(handle_); }
private:
  void* pixels_;
  void* user_data_;
  DestroyBitmapCallback callback_;
  std::atomic<unsigned> references_{0};
};

class CBitmap final : public ultralight::Bitmap {
public:
  // Native C handles are created with one owner. The first AddRef transfers
  // that owner into the wrapper's intrusive count rather than acquiring twice.
  explicit CBitmap(ULBitmap handle) : Bitmap(handle) {}
  ~CBitmap() override { ulDestroyBitmap(handle_); }
  void AddRef() override { references_.fetch_add(1, std::memory_order_relaxed); }
  void Release() override {
    if (references_.fetch_sub(1, std::memory_order_acq_rel) == 1)
      delete this;
  }
  uint32_t width() const override { return ulBitmapGetWidth(handle_); }
  uint32_t height() const override { return ulBitmapGetHeight(handle_); }
  IntRect bounds() const override { return FromC(ulBitmapGetBounds(handle_)); }
  BitmapFormat format() const override { return static_cast<BitmapFormat>(ulBitmapGetFormat(handle_)); }
  uint32_t bpp() const override { return ulBitmapGetBpp(handle_); }
  uint32_t row_bytes() const override { return ulBitmapGetRowBytes(handle_); }
  size_t size() const override { return ulBitmapGetSize(handle_); }
  bool owns_pixels() const override { return ulBitmapOwnsPixels(handle_); }
  void* LockPixels() override { return ulBitmapLockPixels(handle_); }
  void UnlockPixels() override { ulBitmapUnlockPixels(handle_); }
  const void* LockPixels() const override { return ulBitmapLockPixels(handle_); }
  void UnlockPixels() const override { ulBitmapUnlockPixels(handle_); }
  void* raw_pixels() override { return ulBitmapRawPixels(handle_); }
  bool IsEmpty() const override { return ulBitmapIsEmpty(handle_); }
  void Erase() override { ulBitmapErase(handle_); }
  void Set(RefPtr<Bitmap> bitmap) override {
    ulBitmapSet(handle_, bitmap ? bitmap->native_handle() : nullptr);
  }
  bool DrawBitmap(IntRect src_rect, IntRect dest_rect, RefPtr<Bitmap> src,
                  bool pad_repeat) override {
    return ulBitmapDrawBitmap(handle_, ToC(src_rect), ToC(dest_rect),
                              src ? src->native_handle() : nullptr, pad_repeat);
  }
  RefPtr<Buffer> EncodePNG(bool rgba, bool straight) const override {
    auto handle = ulBitmapEncodePNGEx(handle_, rgba, straight);
    return handle ? RefPtr<Buffer>(new CBuffer(handle)) : nullptr;
  }
  bool WritePNG(const char* path, bool rgba, bool straight) const override {
    return ulBitmapWritePNGEx(handle_, path, rgba, straight);
  }
  bool Resample(RefPtr<Bitmap> destination, bool high_quality) override {
    return destination && ulBitmapResample(handle_, destination->native_handle(), high_quality);
  }
  void SwapRedBlueChannels() override { ulBitmapSwapRedBlueChannels(handle_); }
  void ConvertToStraightAlpha() override { ulBitmapConvertToStraightAlpha(handle_); }
  void ConvertToPremultipliedAlpha() override { ulBitmapConvertToPremultipliedAlpha(handle_); }
  bool is_compressed() const override { return ulBitmapIsCompressed(handle_); }
private:
  std::atomic<unsigned> references_{0};
};

} // namespace detail

inline RefPtr<Bitmap> Bitmap::Create() {
  auto handle = ulCreateEmptyBitmap();
  return handle ? RefPtr<Bitmap>(new detail::CBitmap(handle)) : nullptr;
}
inline RefPtr<Bitmap> Bitmap::Create(uint32_t width, uint32_t height, BitmapFormat format) {
  auto handle = ulCreateBitmap(width, height, static_cast<ULBitmapFormat>(format));
  return handle ? RefPtr<Bitmap>(new detail::CBitmap(handle)) : nullptr;
}
inline RefPtr<Bitmap> Bitmap::Create(uint32_t width, uint32_t height, BitmapFormat format,
                                     uint32_t alignment) {
  auto handle = ulCreateBitmapAligned(width, height, static_cast<ULBitmapFormat>(format), alignment);
  return handle ? RefPtr<Bitmap>(new detail::CBitmap(handle)) : nullptr;
}
inline RefPtr<Bitmap> Bitmap::Create(uint32_t width, uint32_t height, BitmapFormat format,
                                     uint32_t row_bytes, const void* pixels, size_t size,
                                     bool should_copy) {
  auto handle = ulCreateBitmapFromPixels(width, height, static_cast<ULBitmapFormat>(format),
                                         row_bytes, pixels, size, should_copy);
  return handle ? RefPtr<Bitmap>(new detail::CBitmap(handle)) : nullptr;
}
inline RefPtr<Bitmap> Bitmap::Create(uint32_t width, uint32_t height, BitmapFormat format,
                                     uint32_t row_bytes, const void* pixels, size_t size,
                                     void* user_data, DestroyBitmapCallback callback) {
  auto handle = ulCreateBitmapFromPixels(width, height, static_cast<ULBitmapFormat>(format),
                                         row_bytes, pixels, size, true);
  return handle ? RefPtr<Bitmap>(new detail::CallbackBitmap(
                    handle, const_cast<void*>(pixels), user_data, callback)) : nullptr;
}
inline RefPtr<Bitmap> Bitmap::Create(const Bitmap& bitmap) {
  auto handle = ulCreateBitmapFromCopy(bitmap.native_handle());
  return handle ? RefPtr<Bitmap>(new detail::CBitmap(handle)) : nullptr;
}

template<typename T>
class LockedPixels {
public:
  LockedPixels(const LockedPixels&) = delete;
  LockedPixels& operator=(const LockedPixels&) = delete;
  LockedPixels(int) = delete;
  explicit LockedPixels(T& lockable) : lockable_(lockable) { lock(); }
  ~LockedPixels() { if (lockable_) lockable_->UnlockPixels(); }
  void* data() { return data_; }
  size_t size() { return size_; }
  explicit operator bool() const { return !!lockable_; }
  LockedPixels(LockedPixels&& other) noexcept
      : lockable_(std::move(other.lockable_)), data_(other.data_), size_(other.size_) {
    other.lockable_ = nullptr;
    other.data_ = nullptr;
    other.size_ = 0;
  }
  LockedPixels& operator=(LockedPixels&& other) noexcept {
    if (this == &other) return *this;
    if (lockable_) lockable_->UnlockPixels();
    lockable_ = std::move(other.lockable_);
    data_ = other.data_;
    size_ = other.size_;
    other.lockable_ = nullptr;
    other.data_ = nullptr;
    other.size_ = 0;
    return *this;
  }
private:
  void lock() {
    if (lockable_) {
      data_ = lockable_->LockPixels();
      size_ = lockable_->size();
    }
  }
  T lockable_;
  void* data_ = nullptr;
  size_t size_ = 0;
};

inline LockedPixels<RefPtr<Bitmap>> Bitmap::LockPixelsSafe() const {
  RefPtr<Bitmap> self(const_cast<Bitmap*>(this));
  return LockedPixels<RefPtr<Bitmap>>(self);
}

} // namespace ultralight
