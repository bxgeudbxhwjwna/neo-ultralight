#ifndef JSValueRef_h
#define JSValueRef_h

#include <JavaScriptCore/JSBase.h>
#include <Ultralight/CAPI/CAPI_JSObject.h>

// BigInt is a standard JSC tag.
#ifndef kJSTypeBigInt
#define kJSTypeBigInt 7
#endif

#ifdef __cplusplus
extern "C" {
#endif
JS_EXPORT JSTypedArrayType JSValueGetTypedArrayType(JSContextRef ctx, JSValueRef value,
  JSValueRef* exception);
#ifdef __cplusplus
}
#endif

#endif
