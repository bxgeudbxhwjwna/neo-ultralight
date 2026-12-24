#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/RefPtr.h>
#include <Ultralight/String.h>
#include <Ultralight/CAPI/CAPI_Types.h>
#include <Ultralight/detail/CHandle.h>

#include <atomic>
#include <cstdint>

namespace ultralight {

class UL_CPP_EXPORT Session {
public:
  virtual ~Session() = default;
  virtual void AddRef() = 0;
  virtual void Release() = 0;
  virtual bool is_persistent() const = 0;
  virtual String name() const = 0;
  virtual uint64_t id() const = 0;
  virtual String disk_path() const = 0;
  ULSession native_handle() const { return handle_; }
protected:
  Session(ULSession handle, bool owned) : handle_(handle), owned_(owned) {}
  ULSession handle_;
  bool owned_;
};

extern "C" {
ULExport void ulDestroySession(ULSession);
ULExport bool ulSessionIsPersistent(ULSession);
ULExport uint64_t ulSessionGetId(ULSession);
ULExport ULString ulSessionGetName(ULSession);
ULExport ULString ulSessionGetDiskPath(ULSession);
}

namespace detail {
class CSession final : public Session {
public:
  CSession(ULSession handle, bool owned) : Session(handle, owned) {}
  ~CSession() override {
    if (owned_)
      ulDestroySession(handle_);
  }
  void AddRef() override { references_.fetch_add(1, std::memory_order_relaxed); }
  void Release() override {
    if (references_.fetch_sub(1, std::memory_order_acq_rel) == 1)
      delete this;
  }
  bool is_persistent() const override { return ulSessionIsPersistent(handle_); }
  String name() const override { return FromBorrowedString(ulSessionGetName(handle_)); }
  uint64_t id() const override { return ulSessionGetId(handle_); }
  String disk_path() const override { return FromBorrowedString(ulSessionGetDiskPath(handle_)); }
private:
  std::atomic<unsigned> references_{0};
};
} // namespace detail

} // namespace ultralight
