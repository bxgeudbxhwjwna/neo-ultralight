#ifndef ULTRALIGHT_STRING_H
#define ULTRALIGHT_STRING_H

#include "String16.h"
#include "String32.h"
#include "String8.h"

#include <cstdint>
#include <string>
#include <string_view>
#include <utility>

namespace ultralight {
namespace detail {

constexpr char32_t kReplacementCharacter = 0xfffd;

inline bool IsValidScalar(char32_t value) {
  return value <= 0x10ffff && !(value >= 0xd800 && value <= 0xdfff);
}

inline void AppendUTF8(std::string& out, char32_t cp) {
  if (!IsValidScalar(cp))
    cp = kReplacementCharacter;
  if (cp <= 0x7f) {
    out.push_back(static_cast<char>(cp));
  } else if (cp <= 0x7ff) {
    out.push_back(static_cast<char>(0xc0 | (cp >> 6)));
    out.push_back(static_cast<char>(0x80 | (cp & 0x3f)));
  } else if (cp <= 0xffff) {
    out.push_back(static_cast<char>(0xe0 | (cp >> 12)));
    out.push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3f)));
    out.push_back(static_cast<char>(0x80 | (cp & 0x3f)));
  } else {
    out.push_back(static_cast<char>(0xf0 | (cp >> 18)));
    out.push_back(static_cast<char>(0x80 | ((cp >> 12) & 0x3f)));
    out.push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3f)));
    out.push_back(static_cast<char>(0x80 | (cp & 0x3f)));
  }
}

inline void AppendUTF16(std::u16string& out, char32_t cp) {
  if (!IsValidScalar(cp))
    cp = kReplacementCharacter;
  if (cp <= 0xffff) {
    out.push_back(static_cast<char16_t>(cp));
  } else {
    cp -= 0x10000;
    out.push_back(static_cast<char16_t>(0xd800 + (cp >> 10)));
    out.push_back(static_cast<char16_t>(0xdc00 + (cp & 0x3ff)));
  }
}

inline void AppendUTF32(std::u32string& out, char32_t cp) {
  out.push_back(IsValidScalar(cp) ? cp : kReplacementCharacter);
}

// Replaces each malformed subsequence with U+FFFD, including overlong encodings,
// surrogate encodings, truncated sequences, and values beyond U+10FFFF.
inline char32_t DecodeUTF8(std::string_view input, size_t& offset) {
  const auto first = static_cast<unsigned char>(input[offset++]);
  if (first < 0x80)
    return first;

  size_t count = 0;
  char32_t cp = 0;
  char32_t minimum = 0;
  if (first >= 0xc2 && first <= 0xdf) {
    count = 1;
    cp = first & 0x1f;
    minimum = 0x80;
  } else if (first >= 0xe0 && first <= 0xef) {
    count = 2;
    cp = first & 0x0f;
    minimum = 0x800;
  } else if (first >= 0xf0 && first <= 0xf4) {
    count = 3;
    cp = first & 0x07;
    minimum = 0x10000;
  } else {
    return kReplacementCharacter;
  }

  if (input.size() - offset < count) {
    for (size_t i = offset; i < input.size(); ++i) {
      if ((static_cast<unsigned char>(input[i]) & 0xc0) != 0x80)
        break;
      ++offset;
    }
    return kReplacementCharacter;
  }

  for (size_t i = 0; i < count; ++i) {
    const auto next = static_cast<unsigned char>(input[offset]);
    if ((next & 0xc0) != 0x80)
      return kReplacementCharacter;
    ++offset;
    cp = (cp << 6) | (next & 0x3f);
  }
  return cp < minimum || !IsValidScalar(cp) ? kReplacementCharacter : cp;
}

inline std::u16string ToUTF16(std::string_view input) {
  std::u16string result;
  result.reserve(input.size());
  for (size_t i = 0; i < input.size();)
    AppendUTF16(result, DecodeUTF8(input, i));
  return result;
}

inline std::u32string ToUTF32(std::string_view input) {
  std::u32string result;
  result.reserve(input.size());
  for (size_t i = 0; i < input.size();)
    AppendUTF32(result, DecodeUTF8(input, i));
  return result;
}

inline char32_t DecodeUTF16(std::u16string_view input, size_t& offset) {
  const char32_t first = input[offset++];
  if (first >= 0xd800 && first <= 0xdbff) {
    if (offset < input.size()) {
      const char32_t second = input[offset];
      if (second >= 0xdc00 && second <= 0xdfff) {
        ++offset;
        return 0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00);
      }
    }
    return kReplacementCharacter;
  }
  return first >= 0xdc00 && first <= 0xdfff ? kReplacementCharacter : first;
}

inline std::string ToUTF8(std::u16string_view input) {
  std::string result;
  result.reserve(input.size());
  for (size_t i = 0; i < input.size();)
    AppendUTF8(result, DecodeUTF16(input, i));
  return result;
}

inline std::u32string ToUTF32(std::u16string_view input) {
  std::u32string result;
  result.reserve(input.size());
  for (size_t i = 0; i < input.size();)
    AppendUTF32(result, DecodeUTF16(input, i));
  return result;
}

inline std::string ToUTF8(std::u32string_view input) {
  std::string result;
  result.reserve(input.size());
  for (char32_t cp : input)
    AppendUTF8(result, cp);
  return result;
}

inline std::u16string ToUTF16(std::u32string_view input) {
  std::u16string result;
  result.reserve(input.size());
  for (char32_t cp : input)
    AppendUTF16(result, cp);
  return result;
}

} // namespace detail

inline String16::String16(const char* utf8)
    : string_(detail::ToUTF16(utf8 ? std::string_view(utf8) : std::string_view{})) {}
inline String16::String16(const char* utf8, size_type length)
    : string_(detail::ToUTF16(utf8 ? std::string_view(utf8, length) : std::string_view{})) {}
inline String16::String16(const String32& utf32) : string_(detail::ToUTF16(utf32.str())) {}
inline String8::String8(const String16& utf16) : string_(detail::ToUTF8(utf16.str())) {}
inline String8::String8(const String32& utf32) : string_(detail::ToUTF8(utf32.str())) {}
inline String32::String32(const String8& utf8) : string_(detail::ToUTF32(utf8.str())) {}
inline String32::String32(const String16& utf16) : string_(detail::ToUTF32(utf16.str())) {}

// UTF-16 is the native representation, matching JNI jchar and the Ultralight API.
class String : public String16 {
public:
  using String16::String16;

  String() = default;
  String(const String16& str) : String16(str) {}
  String(String16&& str) noexcept : String16(std::move(str)) {}
  String(const String8& str) : String16(str.data(), str.size()) {}
  String(const String32& str) : String16(str) {}

  String8 utf8() const { return String8(detail::ToUTF8(str())); }
  String32 utf32() const { return String32(detail::ToUTF32(str())); }

  String& operator=(const char16_t* str) {
    assign(str);
    return *this;
  }
  String& operator=(const char* str) {
    this->str() = detail::ToUTF16(str ? std::string_view(str) : std::string_view{});
    return *this;
  }
  String& operator=(const String8& str) {
    this->str() = detail::ToUTF16(str.str());
    return *this;
  }
  String& operator=(const String16& str) {
    String16::operator=(str);
    return *this;
  }
  String& operator=(String16&& str) noexcept {
    String16::operator=(std::move(str));
    return *this;
  }
};

} // namespace ultralight

#endif // ULTRALIGHT_STRING_H
