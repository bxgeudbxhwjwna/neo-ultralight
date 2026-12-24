#pragma once

#include <Ultralight/ClipboardData.h>
#include <Ultralight/Defines.h>

namespace ultralight {

class UL_CPP_EXPORT Clipboard {
public:
  virtual ~Clipboard() = default;
  virtual void Clear() = 0;
  virtual RefPtr<ClipboardData> Read() = 0;
  virtual void Write(RefPtr<ClipboardData> data) = 0;
};

} // namespace ultralight
