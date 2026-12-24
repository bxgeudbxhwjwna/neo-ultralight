#pragma once

#include <Ultralight/Buffer.h>
#include <Ultralight/Defines.h>
#include <Ultralight/RefPtr.h>
#include <Ultralight/String.h>

#include <atomic>
#include <cstddef>
#include <cstdint>
#include <utility>
#include <vector>

namespace ultralight {

class UL_CPP_EXPORT ClipboardValue {
public:
  ClipboardValue() = default;
  ClipboardValue(std::nullptr_t) {}
  ClipboardValue(const String& text) : kind_(Kind::Text), text_(text) {}
  ClipboardValue(const char* text) : kind_(Kind::Text), text_(text) {}
  ClipboardValue(RefPtr<Buffer> bytes) : kind_(Kind::Bytes), bytes_(std::move(bytes)) {}
  ClipboardValue(const ClipboardValue&) = default;
  ClipboardValue& operator=(const ClipboardValue&) = default;
  ClipboardValue(ClipboardValue&&) noexcept = default;
  ClipboardValue& operator=(ClipboardValue&&) noexcept = default;
  ~ClipboardValue() = default;

  [[nodiscard]] bool is_empty() const { return kind_ == Kind::Empty; }
  [[nodiscard]] bool is_text() const { return kind_ == Kind::Text; }
  [[nodiscard]] bool is_bytes() const { return kind_ == Kind::Bytes && bytes_; }
  [[nodiscard]] const String& text() const { return text_; }
  [[nodiscard]] RefPtr<Buffer> bytes() const { return bytes_; }

private:
  enum class Kind : uint8_t { Empty, Text, Bytes };
  Kind kind_ = Kind::Empty;
  String text_;
  RefPtr<Buffer> bytes_;
};

class UL_CPP_EXPORT ClipboardData {
public:
  static RefPtr<ClipboardData> Create();
  static RefPtr<ClipboardData> Create(const String& text);

  virtual ~ClipboardData() = default;
  virtual void AddRef() = 0;
  virtual void Release() = 0;
  virtual ClipboardData& Set(const String& type, const ClipboardValue& value) = 0;
  virtual ClipboardData& Remove(const String& type) = 0;
  [[nodiscard]] virtual bool Has(const String& type) const = 0;
  [[nodiscard]] virtual ClipboardValue Get(const String& type) const = 0;
  [[nodiscard]] virtual String AsText() const = 0;
  [[nodiscard]] virtual String AsHTML() const = 0;
  [[nodiscard]] virtual size_t size() const = 0;
  [[nodiscard]] virtual String type_at(size_t index) const = 0;
  [[nodiscard]] virtual String source_url() const = 0;
  virtual void set_source_url(const String& url) = 0;
};

namespace detail {
class MemoryClipboardData final : public ClipboardData {
public:
  void AddRef() override { references_.fetch_add(1, std::memory_order_relaxed); }
  void Release() override {
    if (references_.fetch_sub(1, std::memory_order_acq_rel) == 1)
      delete this;
  }
  ClipboardData& Set(const String& type, const ClipboardValue& value) override {
    for (auto& entry : entries_) {
      if (entry.first == type) {
        entry.second = value;
        return *this;
      }
    }
    entries_.emplace_back(type, value);
    return *this;
  }
  ClipboardData& Remove(const String& type) override {
    for (auto it = entries_.begin(); it != entries_.end(); ++it) {
      if (it->first == type) {
        entries_.erase(it);
        break;
      }
    }
    return *this;
  }
  bool Has(const String& type) const override {
    for (const auto& entry : entries_) if (entry.first == type) return true;
    return false;
  }
  ClipboardValue Get(const String& type) const override {
    for (const auto& entry : entries_) if (entry.first == type) return entry.second;
    return nullptr;
  }
  String AsText() const override { return Get("text/plain").text(); }
  String AsHTML() const override { return Get("text/html").text(); }
  size_t size() const override { return entries_.size(); }
  String type_at(size_t index) const override {
    return index < entries_.size() ? entries_[index].first : String();
  }
  String source_url() const override { return source_url_; }
  void set_source_url(const String& url) override { source_url_ = url; }
private:
  std::vector<std::pair<String, ClipboardValue>> entries_;
  String source_url_;
  std::atomic<unsigned> references_{0};
};
} // namespace detail

inline RefPtr<ClipboardData> ClipboardData::Create() {
  return RefPtr<ClipboardData>(new detail::MemoryClipboardData());
}
inline RefPtr<ClipboardData> ClipboardData::Create(const String& text) {
  auto result = Create();
  result->Set("text/plain", text);
  return result;
}

} // namespace ultralight
