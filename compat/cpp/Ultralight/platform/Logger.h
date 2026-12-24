#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/String.h>

namespace ultralight {

enum class LogLevel : uint8_t { Fatal, Error, Warning, Info, Debug };

class UL_CPP_EXPORT Logger {
public:
  virtual ~Logger() = default;
  virtual void LogMessage(LogLevel log_level, const String& message) = 0;
};

} // namespace ultralight
