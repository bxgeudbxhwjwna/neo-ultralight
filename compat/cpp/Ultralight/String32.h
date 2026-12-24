#ifndef ULTRALIGHT_STRING32_H
#define ULTRALIGHT_STRING32_H

#include "Defines.h"

#include <cstdint>
#include <initializer_list>
#include <string>
#include <string_view>

namespace ultralight {

class String8;
class String16;

class String32 {
public:
  using value_type = char32_t;
  using size_type = std::u32string::size_type;
  static constexpr size_type npos = std::u32string::npos;

  String32() = default;
  String32(std::nullptr_t) {}
  String32(const char32_t* str) : string_(str ? str : U"") {}
  String32(const char32_t* str, size_type length)
      : string_(str ? std::u32string(str, length) : std::u32string()) {}
  String32(const uint32_t* str, size_type length)
      : String32(reinterpret_cast<const char32_t*>(str), length) {}
  String32(const std::u32string& str) : string_(str) {}
  String32(std::u32string&& str) noexcept : string_(std::move(str)) {}
  String32(std::u32string_view str) : string_(str) {}
  String32(std::initializer_list<char32_t> chars) : string_(chars) {}
  String32(size_type count, char32_t ch) : string_(count, ch) {}
  String32(const String8& utf8);
  String32(const String16& utf16);

  const char32_t* data() const noexcept { return string_.data(); }
  char32_t* data() noexcept { return string_.data(); }
  const char32_t* c_str() const noexcept { return string_.c_str(); }
  size_type length() const noexcept { return string_.length(); }
  size_type size() const noexcept { return string_.size(); }
  bool empty() const noexcept { return string_.empty(); }
  void clear() noexcept { string_.clear(); }

  char32_t& operator[](size_type index) { return string_[index]; }
  const char32_t& operator[](size_type index) const { return string_[index]; }
  char32_t& at(size_type index) { return string_.at(index); }
  const char32_t& at(size_type index) const { return string_.at(index); }

  auto begin() noexcept { return string_.begin(); }
  auto end() noexcept { return string_.end(); }
  auto begin() const noexcept { return string_.begin(); }
  auto end() const noexcept { return string_.end(); }
  auto cbegin() const noexcept { return string_.cbegin(); }
  auto cend() const noexcept { return string_.cend(); }

  String32& assign(const char32_t* str) {
    string_.assign(str ? str : U"");
    return *this;
  }
  String32& assign(const char32_t* str, size_type length) {
    string_.assign(str ? std::u32string_view(str, length) : std::u32string_view{});
    return *this;
  }
  String32& operator=(const char32_t* str) { return assign(str); }
  String32& operator=(std::nullptr_t) {
    clear();
    return *this;
  }
  String32& operator+=(const String32& other) {
    string_ += other.string_;
    return *this;
  }
  String32& operator+=(const char32_t* str) {
    string_ += str ? str : U"";
    return *this;
  }
  String32& operator+=(char32_t ch) {
    string_ += ch;
    return *this;
  }

  std::u32string& str() noexcept { return string_; }
  const std::u32string& str() const noexcept { return string_; }
  std::u32string& utf32() noexcept { return string_; }
  const std::u32string& utf32() const noexcept { return string_; }
  operator std::u32string_view() const noexcept { return string_; }

private:
  std::u32string string_;
};

inline String32 operator+(String32 lhs, const String32& rhs) {
  lhs += rhs;
  return lhs;
}
inline bool operator==(const String32& a, const String32& b) { return a.str() == b.str(); }
inline bool operator!=(const String32& a, const String32& b) { return !(a == b); }
inline bool operator<(const String32& a, const String32& b) { return a.str() < b.str(); }
inline bool operator==(const String32& a, const char32_t* b) {
  return std::u32string_view(a) == std::u32string_view(b ? b : U"");
}
inline bool operator==(const char32_t* a, const String32& b) { return b == a; }
inline bool operator!=(const String32& a, const char32_t* b) { return !(a == b); }
inline bool operator!=(const char32_t* a, const String32& b) { return !(a == b); }

} // namespace ultralight

#endif // ULTRALIGHT_STRING32_H
