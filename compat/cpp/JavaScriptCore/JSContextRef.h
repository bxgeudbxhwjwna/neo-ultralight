#ifndef JSContextRef_h
#define JSContextRef_h

#include <JavaScriptCore/JSBase.h>
#include <JavaScriptCore/JSObjectRef.h>
#include <JavaScriptCore/JSValueRef.h>

#ifdef __cplusplus
extern "C" {
#endif
JS_EXPORT JSStringRef JSGlobalContextCopyName(JSGlobalContextRef ctx);
JS_EXPORT void JSGlobalContextSetName(JSGlobalContextRef ctx, JSStringRef name);
#ifdef __cplusplus
}
#endif

#endif
