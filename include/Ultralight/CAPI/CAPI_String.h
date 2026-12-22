#ifndef NEO_ULTRALIGHT_CAPI_STRING_H
#define NEO_ULTRALIGHT_CAPI_STRING_H
#include "CAPI_Types.h"
#ifdef __cplusplus
extern "C" {
#endif
ULExport ULString ulCreateString(const char* str);
ULExport ULString ulCreateStringUTF8(const char* str, size_t len);
ULExport ULString ulCreateStringUTF16(const uint16_t* str, size_t len);
ULExport ULString ulCreateStringFromCopy(ULString str);
ULExport void ulDestroyString(ULString str);
ULExport char* ulStringGetData(ULString str);
ULExport size_t ulStringGetLength(ULString str);
ULExport bool ulStringIsEmpty(ULString str);
ULExport void ulStringAssignString(ULString dest, ULString src);
ULExport void ulStringAssignCString(ULString dest, const char* src);
#ifdef __cplusplus
}
#endif
#endif
