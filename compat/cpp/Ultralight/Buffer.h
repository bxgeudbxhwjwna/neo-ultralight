#ifndef ULTRALIGHT_BUFFER_H
#define ULTRALIGHT_BUFFER_H

#include "Defines.h"
#include "RefPtr.h"

#include <cstddef>
#include <cstring>
#include <vector>

namespace ultralight {

using DestroyBufferCallback = void (*)(void* user_data, void* buffer);

class UL_CPP_EXPORT Buffer {
public:
  virtual ~Buffer() = default;

  virtual void* data() = 0;
  virtual size_t size() const = 0;
  virtual bool owns_data() const = 0;
  virtual void Clear() = 0;

  virtual void AddRef() = 0;
  virtual void Release() = 0;

  static RefPtr<Buffer> Create(void* data, size_t size, void* user_data,
                               DestroyBufferCallback destroy_callback);
  static RefPtr<Buffer> CreateFromCopy(const void* data, size_t size);
};

namespace detail {

class VectorBuffer final : public Buffer {
public:
  VectorBuffer(const void* data, size_t size) : bytes_(size) {
    if (size && data)
      std::memcpy(bytes_.data(), data, size);
  }

  void* data() override { return bytes_.empty() ? nullptr : bytes_.data(); }
  size_t size() const override { return bytes_.size(); }
  bool owns_data() const override { return true; }
  void Clear() override { bytes_.clear(); }
  void AddRef() override { ++references_; }
  void Release() override {
    if (--references_ == 0)
      delete this;
  }

private:
  std::vector<unsigned char> bytes_;
  unsigned references_ = 0;
};

class ExternalBuffer final : public Buffer {
public:
  ExternalBuffer(void* data, size_t size, void* user_data,
                 DestroyBufferCallback destroy_callback)
      : data_(data), size_(size), user_data_(user_data),
        destroy_callback_(destroy_callback) {}

  ~ExternalBuffer() override {
    if (destroy_callback_)
      destroy_callback_(user_data_, data_);
  }

  void* data() override { return data_; }
  size_t size() const override { return size_; }
  bool owns_data() const override { return false; }
  void Clear() override {
    if (data_ && size_)
      std::memset(data_, 0, size_);
  }
  void AddRef() override { ++references_; }
  void Release() override {
    if (--references_ == 0)
      delete this;
  }

private:
  void* data_;
  size_t size_;
  void* user_data_;
  DestroyBufferCallback destroy_callback_;
  unsigned references_ = 0;
};

} // namespace detail

inline RefPtr<Buffer> Buffer::Create(void* data, size_t size, void* user_data,
                                     DestroyBufferCallback destroy_callback) {
  return RefPtr<Buffer>(new detail::ExternalBuffer(data, size, user_data, destroy_callback));
}

inline RefPtr<Buffer> Buffer::CreateFromCopy(const void* data, size_t size) {
  if (!data && size)
    return nullptr;
  return RefPtr<Buffer>(new detail::VectorBuffer(data, size));
}

} // namespace ultralight

#endif // ULTRALIGHT_BUFFER_H
