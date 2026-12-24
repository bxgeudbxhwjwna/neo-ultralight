#ifndef JSBase_h
#define JSBase_h

#include <Ultralight/CAPI/CAPI_JavaScript.h>
#include <JavaScriptCore/WebKitAvailability.h>

#ifndef JS_EXPORT
#define JS_EXPORT ULExport
#endif

typedef struct NeoJSPropertyNameArray* JSPropertyNameArrayRef;
typedef void (*JSTypedArrayBytesDeallocator)(void* bytes, void* deallocatorContext);

#endif
