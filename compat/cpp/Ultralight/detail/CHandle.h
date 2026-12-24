#pragma once

#include <Ultralight/String.h>
#include <Ultralight/Geometry.h>
#include <Ultralight/CAPI/CAPI_String.h>

namespace ultralight {
class View;

namespace detail {

inline IntRect FromC(ULIntRect rect) {
  return {rect.left, rect.top, rect.right, rect.bottom};
}
inline ULIntRect ToC(const IntRect& rect) {
  return {rect.left, rect.top, rect.right, rect.bottom};
}
inline String FromBorrowedString(ULString value) {
  if (!value) return String();
  return String(ulStringGetData(value), ulStringGetLength(value));
}
inline ULString MakeString(const String& value) {
  // Pass the native UTF-16 representation directly. This avoids an allocating
  // UTF-8 round-trip through std::string at the C ABI boundary.
  return ulCreateStringUTF16(
      reinterpret_cast<const uint16_t*>(value.data()), value.size());
}

// A C view callback must expose the same CView object that owns its listener.
// Keeping this association also avoids AddRef()/Release() on a raw C handle.
View* FromNativeView(ULView view);
void RegisterNativeView(ULView handle, View* view);
void UnregisterNativeView(ULView handle);

} // namespace detail
} // namespace ultralight
