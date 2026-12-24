#ifndef ULTRALIGHT_GEOMETRY_H
#define ULTRALIGHT_GEOMETRY_H

#include "Defines.h"

#include <algorithm>
#include <type_traits>

namespace ultralight {

template<typename T>
struct TRect {
  T left{};
  T top{};
  T right{};
  T bottom{};

  constexpr TRect() = default;
  constexpr TRect(T left, T top, T right, T bottom)
      : left(left), top(top), right(right), bottom(bottom) {}

  constexpr T width() const { return right - left; }
  constexpr T height() const { return bottom - top; }
  constexpr bool is_empty() const { return width() <= T{} || height() <= T{}; }
  constexpr bool IsEmpty() const { return is_empty(); }

  constexpr bool contains(T x, T y) const {
    return x >= left && x < right && y >= top && y < bottom;
  }
  constexpr bool Contains(T x, T y) const { return contains(x, y); }

  constexpr bool intersects(const TRect& other) const {
    return !is_empty() && !other.is_empty() && left < other.right &&
           right > other.left && top < other.bottom && bottom > other.top;
  }
  constexpr bool Intersects(const TRect& other) const { return intersects(other); }

  constexpr TRect intersect(const TRect& other) const {
    TRect result{std::max(left, other.left), std::max(top, other.top),
                 std::min(right, other.right), std::min(bottom, other.bottom)};
    return result.is_empty() ? TRect{} : result;
  }
  constexpr TRect Intersect(const TRect& other) const { return intersect(other); }

  constexpr TRect unite(const TRect& other) const {
    if (is_empty())
      return other;
    if (other.is_empty())
      return *this;
    return {std::min(left, other.left), std::min(top, other.top),
            std::max(right, other.right), std::max(bottom, other.bottom)};
  }
  constexpr TRect Unite(const TRect& other) const { return unite(other); }

  constexpr void move(T dx, T dy) {
    left += dx;
    right += dx;
    top += dy;
    bottom += dy;
  }
  constexpr void Move(T dx, T dy) { move(dx, dy); }

  constexpr bool operator==(const TRect& other) const {
    return left == other.left && top == other.top && right == other.right && bottom == other.bottom;
  }
  constexpr bool operator!=(const TRect& other) const { return !(*this == other); }
};

using IntRect = TRect<int>;
using Rect = TRect<float>;

static_assert(std::is_standard_layout_v<IntRect> && sizeof(IntRect) == sizeof(int) * 4);
static_assert(std::is_standard_layout_v<Rect> && sizeof(Rect) == sizeof(float) * 4);

} // namespace ultralight

#endif // ULTRALIGHT_GEOMETRY_H
