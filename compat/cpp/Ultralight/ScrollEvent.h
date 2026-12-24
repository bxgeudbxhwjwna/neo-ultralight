#ifndef ULTRALIGHT_SCROLLEVENT_H
#define ULTRALIGHT_SCROLLEVENT_H

#include "Defines.h"

namespace ultralight {

struct UL_CPP_EXPORT ScrollEvent {
  enum Type {
    kType_ScrollByPixel,
    kType_ScrollByPage
  };

  Type type = kType_ScrollByPixel;
  int delta_x = 0;
  int delta_y = 0;
};

} // namespace ultralight

#endif // ULTRALIGHT_SCROLLEVENT_H
