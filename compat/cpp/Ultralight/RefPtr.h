#ifndef ULTRALIGHT_REFPTR_H
#define ULTRALIGHT_REFPTR_H

#include "Defines.h"

#include <cstddef>
#include <type_traits>
#include <utility>

namespace ultralight {

class WeakControlBlock;
class View;

// Public base type used by SDK-facing ref-counted interfaces.
class UL_CPP_EXPORT RefCounted {
public:
  virtual void AddRef() const = 0;
  virtual void Release() const = 0;
  virtual int ref_count() const = 0;
  virtual WeakControlBlock* weak_control_block() const { return nullptr; }
protected:
  virtual ~RefCounted() = default;
};

namespace detail {
template<typename T> inline void RefPtrAddRef(T* ptr) { ptr->AddRef(); }
template<typename T> inline void RefPtrRelease(T* ptr) { ptr->Release(); }
void RefPtrAddRef(View* ptr);
void RefPtrRelease(View* ptr);
}

// Intrusive smart pointer used throughout the Ultralight API. The object owns
// its reference count; constructing a RefPtr from a raw pointer adds a reference.
template<typename T>
class RefPtr {
public:
  using element_type = T;

  constexpr RefPtr() noexcept = default;
  constexpr RefPtr(std::nullptr_t) noexcept {}

  RefPtr(T* ptr) : ptr_(ptr) {
    if (ptr_)
      detail::RefPtrAddRef(ptr_);
  }

  RefPtr(const RefPtr& other) : ptr_(other.ptr_) {
    if (ptr_)
      detail::RefPtrAddRef(ptr_);
  }

  template<typename U, typename = std::enable_if_t<std::is_convertible_v<U*, T*>>>
  RefPtr(const RefPtr<U>& other) : ptr_(other.ptr_) {
    if (ptr_)
      detail::RefPtrAddRef(ptr_);
  }

  RefPtr(RefPtr&& other) noexcept : ptr_(other.ptr_) { other.ptr_ = nullptr; }

  template<typename U, typename = std::enable_if_t<std::is_convertible_v<U*, T*>>>
  RefPtr(RefPtr<U>&& other) noexcept : ptr_(other.ptr_) {
    other.ptr_ = nullptr;
  }

  static RefPtr AdoptRef(T* ptr) noexcept { return RefPtr(ptr, AdoptTag{}); }

  ~RefPtr() { reset(); }

  RefPtr& operator=(T* ptr) {
    assign(ptr, true);
    return *this;
  }

  RefPtr& operator=(std::nullptr_t) noexcept {
    reset();
    return *this;
  }

  RefPtr& operator=(const RefPtr& other) {
    if (this != &other)
      assign(other.ptr_, true);
    return *this;
  }

  template<typename U, typename = std::enable_if_t<std::is_convertible_v<U*, T*>>>
  RefPtr& operator=(const RefPtr<U>& other) {
    assign(other.ptr_, true);
    return *this;
  }

  RefPtr& operator=(RefPtr&& other) noexcept {
    if (this != &other) {
      reset();
      ptr_ = other.ptr_;
      other.ptr_ = nullptr;
    }
    return *this;
  }

  template<typename U, typename = std::enable_if_t<std::is_convertible_v<U*, T*>>>
  RefPtr& operator=(RefPtr<U>&& other) noexcept {
    reset();
    ptr_ = other.ptr_;
    other.ptr_ = nullptr;
    return *this;
  }

  T* get() const noexcept { return ptr_; }
  T* operator->() const noexcept { return ptr_; }
  T& operator*() const noexcept { return *ptr_; }
  explicit operator bool() const noexcept { return ptr_ != nullptr; }

  // Transfers one owned reference to the caller. JNI collectors later balance
  // this reference by calling Release() directly on the returned raw pointer.
  [[nodiscard]] T* LeakRef() noexcept {
    T* result = ptr_;
    ptr_ = nullptr;
    return result;
  }

  void reset(T* ptr = nullptr) { assign(ptr, true); }
  void swap(RefPtr& other) noexcept { std::swap(ptr_, other.ptr_); }

private:
  struct AdoptTag {};
  RefPtr(T* ptr, AdoptTag) noexcept : ptr_(ptr) {}

  void assign(T* ptr, bool add_ref) {
    if (ptr == ptr_)
      return;
    if (add_ref && ptr)
      detail::RefPtrAddRef(ptr);
    T* old = ptr_;
    ptr_ = ptr;
    if (old)
      detail::RefPtrRelease(old);
  }

  T* ptr_ = nullptr;
  template<typename U>
  friend class RefPtr;
};

template<typename T, typename U>
inline bool operator==(const RefPtr<T>& a, const RefPtr<U>& b) noexcept { return a.get() == b.get(); }
template<typename T, typename U>
inline bool operator!=(const RefPtr<T>& a, const RefPtr<U>& b) noexcept { return !(a == b); }
template<typename T>
inline bool operator==(const RefPtr<T>& a, std::nullptr_t) noexcept { return !a; }
template<typename T>
inline bool operator==(std::nullptr_t, const RefPtr<T>& a) noexcept { return !a; }
template<typename T>
inline bool operator!=(const RefPtr<T>& a, std::nullptr_t) noexcept { return static_cast<bool>(a); }
template<typename T>
inline bool operator!=(std::nullptr_t, const RefPtr<T>& a) noexcept { return static_cast<bool>(a); }
template<typename T>
inline void swap(RefPtr<T>& a, RefPtr<T>& b) noexcept { a.swap(b); }

} // namespace ultralight

#endif // ULTRALIGHT_REFPTR_H
