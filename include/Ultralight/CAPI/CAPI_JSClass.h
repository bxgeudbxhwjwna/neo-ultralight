#ifndef NEO_ULTRALIGHT_CAPI_JSCLASS_H
#define NEO_ULTRALIGHT_CAPI_JSCLASS_H
#include "CAPI_JavaScript.h"
#ifdef __cplusplus
extern "C" {
#endif

typedef struct NeoJSPropertyNameAccumulator* JSPropertyNameAccumulatorRef;

typedef unsigned JSClassAttributes;
enum {
  kJSClassAttributeNone = 0,
  kJSClassAttributeNoAutomaticPrototype = 1 << 1
};

typedef void (*JSObjectInitializeCallback)(JSContextRef ctx,
  JSObjectRef object);
typedef void (*JSObjectFinalizeCallback)(JSObjectRef object);
typedef bool (*JSObjectHasPropertyCallback)(JSContextRef ctx,
  JSObjectRef object, JSStringRef property_name);
typedef JSValueRef (*JSObjectGetPropertyCallback)(JSContextRef ctx,
  JSObjectRef object, JSStringRef property_name, JSValueRef* exception);
typedef bool (*JSObjectSetPropertyCallback)(JSContextRef ctx,
  JSObjectRef object, JSStringRef property_name, JSValueRef value,
  JSValueRef* exception);
typedef bool (*JSObjectDeletePropertyCallback)(JSContextRef ctx,
  JSObjectRef object, JSStringRef property_name, JSValueRef* exception);
typedef void (*JSObjectGetPropertyNamesCallback)(JSContextRef ctx,
  JSObjectRef object, JSPropertyNameAccumulatorRef property_names);
typedef JSObjectRef (*JSObjectCallAsConstructorCallback)(JSContextRef ctx,
  JSObjectRef constructor, size_t argument_count,
  const JSValueRef arguments[], JSValueRef* exception);
typedef bool (*JSObjectHasInstanceCallback)(JSContextRef ctx,
  JSObjectRef constructor, JSValueRef possible_instance,
  JSValueRef* exception);
typedef JSValueRef (*JSObjectConvertToTypeCallback)(JSContextRef ctx,
  JSObjectRef object, JSType type, JSValueRef* exception);

typedef struct {
  const char* name;
  JSObjectGetPropertyCallback getProperty;
  JSObjectSetPropertyCallback setProperty;
  JSPropertyAttributes attributes;
} JSStaticValue;

typedef struct {
  const char* name;
  JSObjectCallAsFunctionCallback callAsFunction;
  JSPropertyAttributes attributes;
} JSStaticFunction;

typedef struct {
  int version;
  JSClassAttributes attributes;
  const char* className;
  JSClassRef parentClass;
  const JSStaticValue* staticValues;
  const JSStaticFunction* staticFunctions;
  JSObjectInitializeCallback initialize;
  JSObjectFinalizeCallback finalize;
  JSObjectHasPropertyCallback hasProperty;
  JSObjectGetPropertyCallback getProperty;
  JSObjectSetPropertyCallback setProperty;
  JSObjectDeletePropertyCallback deleteProperty;
  JSObjectGetPropertyNamesCallback getPropertyNames;
  JSObjectCallAsFunctionCallback callAsFunction;
  JSObjectCallAsConstructorCallback callAsConstructor;
  JSObjectHasInstanceCallback hasInstance;
  JSObjectConvertToTypeCallback convertToType;
  void* privateData; /* Version 1000 class-private data. */
} JSClassDefinition;

/* Header-local convenience value, not an exported JSC data symbol. */
static const JSClassDefinition kJSClassDefinitionEmpty = {
  0, kJSClassAttributeNone, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
};

/* Class definitions, member names, and arrays are copied by JSClassCreate. */
ULExport JSClassRef JSClassCreate(const JSClassDefinition* definition);
ULExport JSClassRef JSClassRetain(JSClassRef js_class);
ULExport void JSClassRelease(JSClassRef js_class);
ULExport void JSPropertyNameAccumulatorAddName(
  JSPropertyNameAccumulatorRef accumulator, JSStringRef name);
/* The ordinary JSObjectMake symbol remains owned by CAPI_JavaScript.h. */
ULExport JSObjectRef NeoJSObjectMakeWithClass(JSContextRef ctx,
  JSClassRef js_class, void* data);
ULExport JSObjectRef JSObjectMakeConstructor(JSContextRef ctx,
  JSClassRef js_class, JSObjectCallAsConstructorCallback call_as_constructor);

#ifdef __cplusplus
}
#endif
#endif
