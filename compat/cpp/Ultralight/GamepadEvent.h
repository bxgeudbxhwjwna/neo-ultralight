#pragma once
#include <Ultralight/Defines.h>
#include <Ultralight/String.h>
namespace ultralight {
class UL_CPP_EXPORT GamepadEvent {
public:
  enum Type { kType_GamepadConnected, kType_GamepadDisconnected };
  Type type = kType_GamepadConnected;
  uint32_t index = 0;
};
class UL_CPP_EXPORT GamepadAxisEvent {
public:
  uint32_t index = 0;
  uint32_t axis_index = 0;
  double value = 0.0;
};
class UL_CPP_EXPORT GamepadButtonEvent {
public:
  uint32_t index = 0;
  uint32_t button_index = 0;
  double value = 0.0;
};
} // namespace ultralight
