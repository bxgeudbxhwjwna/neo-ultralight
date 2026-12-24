#ifndef JSObjectRef_h
#define JSObjectRef_h

#include <JavaScriptCore/JSBase.h>
#include <JavaScriptCore/JSValueRef.h>
#include <Ultralight/CAPI/CAPI_JSClass.h>

#ifdef __cplusplus
extern "C" {
#endif
JS_EXPORT JSObjectRef JSObjectMakeConstructor(JSContextRef ctx, JSClassRef js_class,
  JSObjectCallAsConstructorCallback call_as_constructor);
JS_EXPORT JSValueRef JSObjectCallAsFunction(JSContextRef ctx, JSObjectRef object,
  JSObjectRef this_object, size_t argument_count, const JSValueRef arguments[],
  JSValueRef* exception);
JS_EXPORT JSObjectRef JSObjectCallAsConstructor(JSContextRef ctx, JSObjectRef object,
  size_t argument_count, const JSValueRef arguments[], JSValueRef* exception);
JS_EXPORT bool JSObjectIsFunction(JSContextRef ctx, JSObjectRef object);
JS_EXPORT bool JSObjectIsConstructor(JSContextRef ctx, JSObjectRef object);
JS_EXPORT JSValueRef JSObjectGetPropertyAtIndex(JSContextRef ctx, JSObjectRef object,
  unsigned property_index, JSValueRef* exception);
JS_EXPORT void JSObjectSetPropertyAtIndex(JSContextRef ctx, JSObjectRef object,
  unsigned property_index, JSValueRef value, JSValueRef* exception);
JS_EXPORT bool JSObjectHasPropertyForKey(JSContextRef ctx, JSObjectRef object,
  JSValueRef property_key, JSValueRef* exception);
JS_EXPORT JSValueRef JSObjectGetPropertyForKey(JSContextRef ctx, JSObjectRef object,
  JSValueRef property_key, JSValueRef* exception);
JS_EXPORT void JSObjectSetPropertyForKey(JSContextRef ctx, JSObjectRef object,
  JSValueRef property_key, JSValueRef value, JSPropertyAttributes attributes,
  JSValueRef* exception);
JS_EXPORT bool JSObjectDeletePropertyForKey(JSContextRef ctx, JSObjectRef object,
  JSValueRef property_key, JSValueRef* exception);
JS_EXPORT bool JSValueIsObjectOfClass(JSContextRef ctx, JSValueRef value, JSClassRef js_class);
JS_EXPORT JSValueRef JSObjectGetPrototype(JSContextRef ctx, JSObjectRef object);
JS_EXPORT void JSObjectSetPrototype(JSContextRef ctx, JSObjectRef object, JSValueRef value);
JS_EXPORT JSPropertyNameArrayRef JSObjectCopyPropertyNames(JSContextRef ctx, JSObjectRef object);
JS_EXPORT size_t JSPropertyNameArrayGetCount(JSPropertyNameArrayRef array);
JS_EXPORT JSStringRef JSPropertyNameArrayGetNameAtIndex(JSPropertyNameArrayRef array, size_t index);
JS_EXPORT void JSPropertyNameArrayRelease(JSPropertyNameArrayRef array);
#ifdef __cplusplus
}
#endif

#endif
