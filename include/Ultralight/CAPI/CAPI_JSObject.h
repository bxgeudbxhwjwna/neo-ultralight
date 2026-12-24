#ifndef NEO_ULTRALIGHT_CAPI_JSOBJECT_H
#define NEO_ULTRALIGHT_CAPI_JSOBJECT_H
#include "CAPI_JSClass.h"
#ifdef __cplusplus
extern "C" {
#endif

typedef struct NeoJSPropertyNameArray* JSPropertyNameArrayRef;
typedef enum {
  kJSTypedArrayTypeInt8Array,
  kJSTypedArrayTypeInt16Array,
  kJSTypedArrayTypeInt32Array,
  kJSTypedArrayTypeUint8Array,
  kJSTypedArrayTypeUint8ClampedArray,
  kJSTypedArrayTypeUint16Array,
  kJSTypedArrayTypeUint32Array,
  kJSTypedArrayTypeFloat32Array,
  kJSTypedArrayTypeFloat64Array,
  kJSTypedArrayTypeArrayBuffer,
  kJSTypedArrayTypeNone,
  kJSTypedArrayTypeBigInt64Array,
  kJSTypedArrayTypeBigUint64Array
} JSTypedArrayType;

ULExport JSValueRef JSObjectCallAsFunction(JSContextRef ctx, JSObjectRef object,
  JSObjectRef this_object, size_t argument_count, const JSValueRef arguments[],
  JSValueRef* exception);
ULExport JSObjectRef JSObjectCallAsConstructor(JSContextRef ctx, JSObjectRef object,
  size_t argument_count, const JSValueRef arguments[], JSValueRef* exception);
ULExport bool JSObjectIsFunction(JSContextRef ctx, JSObjectRef object);
ULExport bool JSObjectIsConstructor(JSContextRef ctx, JSObjectRef object);
ULExport JSValueRef JSObjectGetPropertyAtIndex(JSContextRef ctx, JSObjectRef object,
  unsigned property_index, JSValueRef* exception);
ULExport void JSObjectSetPropertyAtIndex(JSContextRef ctx, JSObjectRef object,
  unsigned property_index, JSValueRef value, JSValueRef* exception);
ULExport bool JSObjectHasPropertyForKey(JSContextRef ctx, JSObjectRef object,
  JSValueRef property_key, JSValueRef* exception);
ULExport JSValueRef JSObjectGetPropertyForKey(JSContextRef ctx, JSObjectRef object,
  JSValueRef property_key, JSValueRef* exception);
ULExport void JSObjectSetPropertyForKey(JSContextRef ctx, JSObjectRef object,
  JSValueRef property_key, JSValueRef value, JSPropertyAttributes attributes,
  JSValueRef* exception);
ULExport bool JSObjectDeletePropertyForKey(JSContextRef ctx, JSObjectRef object,
  JSValueRef property_key, JSValueRef* exception);
ULExport bool JSValueIsObjectOfClass(JSContextRef ctx, JSValueRef value, JSClassRef js_class);
ULExport JSValueRef JSObjectGetPrototype(JSContextRef ctx, JSObjectRef object);
ULExport void JSObjectSetPrototype(JSContextRef ctx, JSObjectRef object, JSValueRef value);
ULExport JSPropertyNameArrayRef JSObjectCopyPropertyNames(JSContextRef ctx, JSObjectRef object);
ULExport size_t JSPropertyNameArrayGetCount(JSPropertyNameArrayRef array);
ULExport JSStringRef JSPropertyNameArrayGetNameAtIndex(JSPropertyNameArrayRef array, size_t index);
ULExport void JSPropertyNameArrayRelease(JSPropertyNameArrayRef array);
ULExport JSTypedArrayType JSValueGetTypedArrayType(JSContextRef ctx, JSValueRef value,
  JSValueRef* exception);

#ifdef __cplusplus
}
#endif
#endif
