#ifndef ULTRALIGHT_STRING8_H
#define ULTRALIGHT_STRING8_H

#include "Defines.h"

#include <cstddef>
#include <initializer_list>
#include <string>
#include <string_view>

namespace ultralight {

class String16;
class String32;

class String8 {
public:
  using value_type = char;
  using size_type = std::string::size_type;
  static constexpr size_type npos = std::string::npos;

  String8() = default;
  String8(std::nullptr_t) {}
  String8(const char* str) : string_(str ? str : "") {}
  String8(const char* str, size_type length)
      : string_(str ? std::string(str, length) : std::string()) {}
  String8(const std::string& str) : string_(str) {}
  String8(std::string&& str) noexcept : string_(std::move(str)) {}
  String8(std::string_view str) : string_(str) {}
  String8(std::initializer_list<char> chars) : string_(chars) {}
  String8(size_type count, char ch) : string_(count, ch) {}
  String8(const String16& utf16);
  String8(const String32& utf32);

  const char* data() const noexcept { return string_.data(); }
  char* data() noexcept { return string_.data(); }
  const char* c_str() const noexcept { return string_.c_str(); }
  size_type length() const noexcept { return string_.length(); }
  size_type size() const noexcept { return string_.size(); }
  bool empty() const noexcept { return string_.empty(); }
  void clear() noexcept { string_.clear(); }

  char& operator[](size_type index) { return string_[index]; }
  const char& operator[](size_type index) const { return string_[index]; }
  char& at(size_type index) { return string_.at(index); }
  const char& at(size_type index) const { return string_.at(index); }

  auto begin() noexcept { return string_.begin(); }
  auto end() noexcept { return string_.end(); }
  auto begin() const noexcept { return string_.begin(); }
  auto end() const noexcept { return string_.end(); }
  auto cbegin() const noexcept { return string_.cbegin(); }
  auto cend() const noexcept { return string_.cend(); }

  String8& assign(const char* str) {
    string_.assign(str ? str : "");
    return *this;
  }
  String8& assign(const char* str, size_type length) {
    string_.assign(str ? std::string_view(str, length) : std::string_view{});
    return *this;
  }
  String8& operator=(const char* str) { return assign(str); }
  String8& operator=(std::nullptr_t) {
    clear();
    return *this;
  }
  String8& operator+=(const String8& other) {
    string_ += other.string_;
    return *this;
  }
  String8& operator+=(const char* str) {
    string_ += str ? str : "";
    return *this;
  }
  String8& operator+=(char ch) {
    string_ += ch;
    return *this;
  }

  std::string& str() noexcept { return string_; }
  const std::string& str() const noexcept { return string_; }
  std::string& utf8() noexcept { return string_; }
  const std::string& utf8() const noexcept { return string_; }
  operator std::string_view() const noexcept { return string_; }

private:
  std::string string_;
};

inline String8 operator+(String8 lhs, const String8& rhs) {
  lhs += rhs;
  return lhs;
}
inline bool operator==(const String8& a, const String8& b) { return a.str() == b.str(); }
inline bool operator!=(const String8& a, const String8& b) { return !(a == b); }
inline bool operator<(const String8& a, const String8& b) { return a.str() < b.str(); }
inline bool operator==(const String8& a, const char* b) {
  return std::string_view(a) == std::string_view(b ? b : "");
}
inline bool operator==(const char* a, const String8& b) { return b == a; }
inline bool operator!=(const String8& a, const char* b) { return !(a == b); }
inline bool operator!=(const char* a, const String8& b) { return !(a == b); }

} // namespace ultralight

#endif // ULTRALIGHT_STRING8_H
