#ifndef ULTRALIGHT_MOUSEEVENT_H
#define ULTRALIGHT_MOUSEEVENT_H

#include "Defines.h"

namespace ultralight {

struct UL_CPP_EXPORT MouseEvent {
  enum Type {
    kType_MouseMoved,
    kType_MouseDown,
    kType_MouseUp
  };

  enum Button {
    kButton_None = 0,
    kButton_Left,
    kButton_Middle,
    kButton_Right
  };

  Type type = kType_MouseMoved;
  int x = 0;
  int y = 0;
  Button button = kButton_None;
};

} // namespace ultralight

#endif // ULTRALIGHT_MOUSEEVENT_H
