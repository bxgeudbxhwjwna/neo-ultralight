#ifndef ULTRALIGHT_STRING16_H
#define ULTRALIGHT_STRING16_H

#include "Defines.h"

#include <cstdint>
#include <cstring>
#include <initializer_list>
#include <string>
#include <string_view>

namespace ultralight {

class String32;

// An owning UTF-16 string. Unlike wchar_t strings this has the same 16-bit
// representation on every platform and can safely be passed to JNI NewString.
class String16 {
public:
  using value_type = char16_t;
  using size_type = std::u16string::size_type;
  static constexpr size_type npos = std::u16string::npos;

  String16() = default;
  String16(std::nullptr_t) {}
  String16(const char16_t* str) : string_(str ? str : u"") {}
  String16(const char16_t* str, size_type length)
      : string_(str ? std::u16string(str, length) : std::u16string()) {}
  String16(const uint16_t* str, size_type length)
      : String16(reinterpret_cast<const char16_t*>(str), length) {}
  String16(const std::u16string& str) : string_(str) {}
  String16(std::u16string&& str) noexcept : string_(std::move(str)) {}
  String16(std::u16string_view str) : string_(str) {}
  String16(std::initializer_list<char16_t> chars) : string_(chars) {}
  String16(size_type count, char16_t ch) : string_(count, ch) {}
  String16(const char* utf8);
  String16(const char* utf8, size_type length);
  String16(const String32& utf32);

  const char16_t* data() const noexcept { return string_.data(); }
  char16_t* data() noexcept { return string_.data(); }
  const char16_t* c_str() const noexcept { return string_.c_str(); }
  size_type length() const noexcept { return string_.length(); }
  size_type size() const noexcept { return string_.size(); }
  bool empty() const noexcept { return string_.empty(); }
  void clear() noexcept { string_.clear(); }

  char16_t& operator[](size_type index) { return string_[index]; }
  const char16_t& operator[](size_type index) const { return string_[index]; }
  char16_t& at(size_type index) { return string_.at(index); }
  const char16_t& at(size_type index) const { return string_.at(index); }

  auto begin() noexcept { return string_.begin(); }
  auto end() noexcept { return string_.end(); }
  auto begin() const noexcept { return string_.begin(); }
  auto end() const noexcept { return string_.end(); }
  auto cbegin() const noexcept { return string_.cbegin(); }
  auto cend() const noexcept { return string_.cend(); }

  String16& assign(const char16_t* str) {
    string_.assign(str ? str : u"");
    return *this;
  }
  String16& assign(const char16_t* str, size_type length) {
    string_.assign(str ? std::u16string_view(str, length) : std::u16string_view{});
    return *this;
  }
  String16& operator=(const char16_t* str) { return assign(str); }
  String16& operator=(std::nullptr_t) {
    clear();
    return *this;
  }
  String16& operator+=(const String16& other) {
    string_ += other.string_;
    return *this;
  }
  String16& operator+=(const char16_t* str) {
    string_ += str ? str : u"";
    return *this;
  }
  String16& operator+=(char16_t ch) {
    string_ += ch;
    return *this;
  }

  std::u16string& str() noexcept { return string_; }
  const std::u16string& str() const noexcept { return string_; }
  std::u16string& utf16() noexcept { return string_; }
  const std::u16string& utf16() const noexcept { return string_; }
  operator std::u16string_view() const noexcept { return string_; }

private:
  std::u16string string_;
};

inline String16 operator+(String16 lhs, const String16& rhs) {
  lhs += rhs;
  return lhs;
}

inline bool operator==(const String16& a, const String16& b) { return a.str() == b.str(); }
inline bool operator!=(const String16& a, const String16& b) { return !(a == b); }
inline bool operator<(const String16& a, const String16& b) { return a.str() < b.str(); }
inline bool operator==(const String16& a, const char16_t* b) {
  return std::u16string_view(a) == std::u16string_view(b ? b : u"");
}
inline bool operator==(const char16_t* a, const String16& b) { return b == a; }
inline bool operator!=(const String16& a, const char16_t* b) { return !(a == b); }
inline bool operator!=(const char16_t* a, const String16& b) { return !(a == b); }

} // namespace ultralight

#endif // ULTRALIGHT_STRING16_H
