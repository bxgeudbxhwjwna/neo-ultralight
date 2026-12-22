#ifndef NEO_ULTRALIGHT_CAPI_SURFACE_H
#define NEO_ULTRALIGHT_CAPI_SURFACE_H
#include "CAPI_Types.h"
#ifdef __cplusplus
extern "C" {
#endif
ULExport uint32_t ulSurfaceGetWidth(ULSurface surface);
ULExport uint32_t ulSurfaceGetHeight(ULSurface surface);
ULExport uint32_t ulSurfaceGetRowBytes(ULSurface surface);
ULExport size_t ulSurfaceGetSize(ULSurface surface);
ULExport void* ulSurfaceLockPixels(ULSurface surface);
ULExport void ulSurfaceUnlockPixels(ULSurface surface);
ULExport void ulSurfaceResize(ULSurface surface, uint32_t width, uint32_t height);
ULExport void ulSurfaceSetDirtyBounds(ULSurface surface, ULIntRect bounds);
ULExport ULIntRect ulSurfaceGetDirtyBounds(ULSurface surface);
ULExport void ulSurfaceClearDirtyBounds(ULSurface surface);
ULExport bool ulSurfaceScroll(ULSurface surface, ULIntRect rect, int dx, int dy);
ULExport void ulSurfaceShiftPixels(void* pixels, uint32_t row_bytes, ULIntRect rect, int dx, int dy);
ULExport uint32_t ulSurfaceGetDirtyRectCount(ULSurface surface);
ULExport ULIntRect ulSurfaceGetDirtyRect(ULSurface surface, uint32_t index);
ULExport void* ulSurfaceGetUserData(ULSurface surface);
ULExport ULBitmap ulBitmapSurfaceGetBitmap(ULBitmapSurface surface);
#ifdef __cplusplus
}
#endif
#endif
