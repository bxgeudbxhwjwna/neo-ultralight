#ifndef JSStringRef_h
#define JSStringRef_h

#include <JavaScriptCore/JSBase.h>

#ifdef __cplusplus
extern "C" {
#endif
JS_EXPORT bool JSStringIsEqual(JSStringRef a, JSStringRef b);
JS_EXPORT bool JSStringIsEqualToUTF8CString(JSStringRef a, const char* b);
#ifdef __cplusplus
}
#endif

#endif
