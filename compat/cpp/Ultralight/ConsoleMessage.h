#ifndef ULTRALIGHT_CONSOLEMESSAGE_H
#define ULTRALIGHT_CONSOLEMESSAGE_H

#include "String.h"

#include <Ultralight/CAPI/CAPI_JavaScript.h>

#include <cstdint>

namespace ultralight {

enum MessageSource {
  kMessageSource_XML = 0,
  kMessageSource_JS,
  kMessageSource_Network,
  kMessageSource_ConsoleAPI,
  kMessageSource_Storage,
  kMessageSource_AppCache,
  kMessageSource_Rendering,
  kMessageSource_CSS,
  kMessageSource_Security,
  kMessageSource_ContentBlocker,
  kMessageSource_Media,
  kMessageSource_MediaSource,
  kMessageSource_WebRTC,
  kMessageSource_ITPDebug,
  kMessageSource_PrivateClickMeasurement,
  kMessageSource_PaymentRequest,
  kMessageSource_Other,
  kMessageSource_NativeAPI
};

enum MessageType {
  kMessageType_Log = 0,
  kMessageType_Dir,
  kMessageType_DirXML,
  kMessageType_Table,
  kMessageType_Trace,
  kMessageType_StartGroup,
  kMessageType_StartGroupCollapsed,
  kMessageType_EndGroup,
  kMessageType_Clear,
  kMessageType_Assert,
  kMessageType_Timing,
  kMessageType_Profile,
  kMessageType_ProfileEnd
};

enum MessageLevel {
  kMessageLevel_Log = 0,
  kMessageLevel_Warning,
  kMessageLevel_Error,
  kMessageLevel_Debug,
  kMessageLevel_Info
};

class UL_CPP_EXPORT ConsoleMessage {
public:
  virtual ~ConsoleMessage() = default;
  virtual MessageSource source() const = 0;
  virtual MessageType type() const = 0;
  virtual MessageLevel level() const = 0;
  virtual String message() const = 0;
  virtual uint32_t line_number() const = 0;
  virtual uint32_t column_number() const = 0;
  virtual String source_id() const = 0;
  virtual JSContextRef argument_context() const = 0;
  virtual uint32_t num_arguments() const = 0;
  virtual JSValueRef argument_at(uint32_t index) const = 0;
};

} // namespace ultralight

#endif // ULTRALIGHT_CONSOLEMESSAGE_H
