#ifndef NEO_ULTRALIGHT_CAPI_JAVASCRIPT_H
#define NEO_ULTRALIGHT_CAPI_JAVASCRIPT_H
#include "CAPI_Types.h"
#ifdef __cplusplus
extern "C" {
#endif

typedef struct NeoJSString* JSStringRef;
typedef const struct NeoJSContextGroup* JSContextGroupRef;
typedef const struct NeoJSGlobalContext* JSContextRef;
typedef struct NeoJSGlobalContext* JSGlobalContextRef;
typedef const struct NeoJSValue* JSValueRef;
typedef struct NeoJSValue* JSObjectRef;
typedef struct NeoJSClass* JSClassRef;
typedef uint16_t JSChar;

typedef enum {
  kJSTypeUndefined,
  kJSTypeNull,
  kJSTypeBoolean,
  kJSTypeNumber,
  kJSTypeString,
  kJSTypeObject,
  kJSTypeSymbol,
  kJSTypeBigInt
} JSType;

typedef unsigned JSPropertyAttributes;
enum {
  kJSPropertyAttributeNone = 0,
  kJSPropertyAttributeReadOnly = 1 << 1,
  kJSPropertyAttributeDontEnum = 1 << 2,
  kJSPropertyAttributeDontDelete = 1 << 3
};

typedef JSValueRef (*JSObjectCallAsFunctionCallback)(JSContextRef ctx,
  JSObjectRef function, JSObjectRef this_object, size_t argument_count,
  const JSValueRef arguments[], JSValueRef* exception);

/* Strings returned by Create/Copy/Retain must be released by the caller. */
ULExport JSStringRef JSStringCreateWithUTF8CString(const char* string);
ULExport JSStringRef JSStringCreateWithCharacters(const JSChar* chars,
  size_t length);
ULExport JSStringRef JSStringRetain(JSStringRef string);
ULExport void JSStringRelease(JSStringRef string);
ULExport size_t JSStringGetLength(JSStringRef string);
/* The UTF-16 buffer is borrowed and remains valid while string is live. */
ULExport const JSChar* JSStringGetCharactersPtr(JSStringRef string);
ULExport size_t JSStringGetMaximumUTF8CStringSize(JSStringRef string);
ULExport size_t JSStringGetUTF8CString(JSStringRef string, char* buffer,
  size_t buffer_size);
ULExport bool JSStringIsEqual(JSStringRef left, JSStringRef right);
ULExport bool JSStringIsEqualToUTF8CString(JSStringRef string,
  const char* buffer);

ULExport JSContextGroupRef JSContextGroupCreate(void);
ULExport JSContextGroupRef JSContextGroupRetain(JSContextGroupRef group);
ULExport void JSContextGroupRelease(JSContextGroupRef group);
ULExport JSGlobalContextRef JSGlobalContextCreate(JSClassRef global_object_class);
ULExport JSGlobalContextRef JSGlobalContextCreateInGroup(JSContextGroupRef group,
  JSClassRef global_object_class);
ULExport JSGlobalContextRef JSGlobalContextRetain(JSGlobalContextRef ctx);
ULExport void JSGlobalContextRelease(JSGlobalContextRef ctx);
/* CopyName returns a new reference, or NULL if no name has been assigned. */
ULExport JSStringRef JSGlobalContextCopyName(JSGlobalContextRef ctx);
ULExport void JSGlobalContextSetName(JSGlobalContextRef ctx, JSStringRef name);
/* Global context and group accessors return borrowed handles. */
ULExport JSGlobalContextRef JSContextGetGlobalContext(JSContextRef ctx);
ULExport JSContextGroupRef JSContextGetGroup(JSContextRef ctx);
/* Values returned to C remain valid until their global context is released. */
ULExport JSObjectRef JSContextGetGlobalObject(JSContextRef ctx);

ULExport JSValueRef JSEvaluateScript(JSContextRef ctx, JSStringRef script,
  JSObjectRef this_object, JSStringRef url, int starting_line_number,
  JSValueRef* exception);
ULExport bool JSCheckScriptSyntax(JSContextRef ctx, JSStringRef script,
  JSStringRef source_url, int starting_line_number, JSValueRef* exception);
ULExport void JSGarbageCollect(JSContextRef ctx);

ULExport JSValueRef JSValueMakeUndefined(JSContextRef ctx);
ULExport JSValueRef JSValueMakeNull(JSContextRef ctx);
ULExport JSValueRef JSValueMakeBoolean(JSContextRef ctx, bool value);
ULExport JSValueRef JSValueMakeNumber(JSContextRef ctx, double value);
ULExport JSValueRef JSValueMakeString(JSContextRef ctx, JSStringRef string);
ULExport JSValueRef JSValueMakeSymbol(JSContextRef ctx, JSStringRef description);
ULExport JSValueRef JSValueMakeFromJSONString(JSContextRef ctx, JSStringRef json);
ULExport JSType JSValueGetType(JSContextRef ctx, JSValueRef value);
ULExport bool JSValueIsUndefined(JSContextRef ctx, JSValueRef value);
ULExport bool JSValueIsNull(JSContextRef ctx, JSValueRef value);
ULExport bool JSValueIsBoolean(JSContextRef ctx, JSValueRef value);
ULExport bool JSValueIsNumber(JSContextRef ctx, JSValueRef value);
ULExport bool JSValueIsString(JSContextRef ctx, JSValueRef value);
ULExport bool JSValueIsSymbol(JSContextRef ctx, JSValueRef value);
ULExport bool JSValueIsObject(JSContextRef ctx, JSValueRef value);
ULExport bool JSValueIsArray(JSContextRef ctx, JSValueRef value);
ULExport bool JSValueIsDate(JSContextRef ctx, JSValueRef value);
ULExport double JSValueToNumber(JSContextRef ctx, JSValueRef value,
  JSValueRef* exception);
ULExport bool JSValueToBoolean(JSContextRef ctx, JSValueRef value);
ULExport JSStringRef JSValueToStringCopy(JSContextRef ctx, JSValueRef value,
  JSValueRef* exception);
ULExport JSObjectRef JSValueToObject(JSContextRef ctx, JSValueRef value,
  JSValueRef* exception);
ULExport bool JSValueIsEqual(JSContextRef ctx, JSValueRef left,
  JSValueRef right, JSValueRef* exception);
ULExport bool JSValueIsStrictEqual(JSContextRef ctx, JSValueRef left,
  JSValueRef right);
ULExport bool JSValueIsInstanceOfConstructor(JSContextRef ctx, JSValueRef value,
  JSObjectRef constructor, JSValueRef* exception);
ULExport JSStringRef JSValueCreateJSONString(JSContextRef ctx, JSValueRef value,
  unsigned indent, JSValueRef* exception);
/* Values are rooted for their context lifetime; these operations are no-ops. */
ULExport void JSValueProtect(JSContextRef ctx, JSValueRef value);
ULExport void JSValueUnprotect(JSContextRef ctx, JSValueRef value);

/* Optional JSClass definitions are declared in CAPI_JSClass.h. */
ULExport JSObjectRef JSObjectMake(JSContextRef ctx, JSClassRef js_class,
  void* data);
ULExport JSObjectRef JSObjectMakeArray(JSContextRef ctx, size_t argument_count,
  const JSValueRef arguments[], JSValueRef* exception);
ULExport JSObjectRef JSObjectMakeDate(JSContextRef ctx, size_t argument_count,
  const JSValueRef arguments[], JSValueRef* exception);
ULExport JSObjectRef JSObjectMakeError(JSContextRef ctx, size_t argument_count,
  const JSValueRef arguments[], JSValueRef* exception);
ULExport JSObjectRef JSObjectMakeRegExp(JSContextRef ctx, size_t argument_count,
  const JSValueRef arguments[], JSValueRef* exception);
ULExport JSValueRef JSObjectGetProperty(JSContextRef ctx, JSObjectRef object,
  JSStringRef property_name, JSValueRef* exception);
ULExport bool JSObjectHasProperty(JSContextRef ctx, JSObjectRef object,
  JSStringRef property_name);
ULExport void JSObjectSetProperty(JSContextRef ctx, JSObjectRef object,
  JSStringRef property_name, JSValueRef value, JSPropertyAttributes attributes,
  JSValueRef* exception);
ULExport bool JSObjectDeleteProperty(JSContextRef ctx, JSObjectRef object,
  JSStringRef property_name, JSValueRef* exception);
ULExport JSObjectRef JSObjectMakeFunction(JSContextRef ctx,
  JSStringRef name, unsigned parameter_count,
  const JSStringRef parameter_names[], JSStringRef body,
  JSStringRef source_url, int starting_line_number, JSValueRef* exception);
ULExport bool JSObjectSetPrivate(JSObjectRef object, void* data);
ULExport void* JSObjectGetPrivate(JSObjectRef object);
/* Callback arguments and callback return values are borrowed. */
ULExport JSObjectRef JSObjectMakeFunctionWithCallback(JSContextRef ctx,
  JSStringRef name, JSObjectCallAsFunctionCallback call_as_function);

#ifdef __cplusplus
}
#endif
#endif
