#ifndef NEO_ULTRALIGHT_CAPI_BITMAP_H
#define NEO_ULTRALIGHT_CAPI_BITMAP_H
#include "CAPI_Types.h"
#ifdef __cplusplus
extern "C" {
#endif
typedef struct { uint32_t block_width, block_height, block_bytes; } ULBitmapFormatInfo;
ULExport ULBitmapFormatInfo ulGetBitmapFormatInfo(ULBitmapFormat format);
ULExport bool ulIsCompressedFormat(ULBitmapFormat format);
ULExport ULBitmap ulCreateEmptyBitmap(void);
ULExport ULBitmap ulCreateBitmap(uint32_t width, uint32_t height, ULBitmapFormat format);
ULExport ULBitmap ulCreateBitmapAligned(uint32_t width, uint32_t height, ULBitmapFormat format, uint32_t alignment);
ULExport ULBitmap ulCreateBitmapFromPixels(uint32_t width, uint32_t height, ULBitmapFormat format, uint32_t row_bytes, const void* pixels, size_t size, bool should_copy);
ULExport ULBitmap ulCreateBitmapFromCopy(ULBitmap bitmap);
ULExport void ulDestroyBitmap(ULBitmap bitmap);
ULExport uint32_t ulBitmapGetWidth(ULBitmap bitmap);
ULExport uint32_t ulBitmapGetHeight(ULBitmap bitmap);
ULExport ULIntRect ulBitmapGetBounds(ULBitmap bitmap);
ULExport ULBitmapFormat ulBitmapGetFormat(ULBitmap bitmap);
ULExport uint32_t ulBitmapGetBpp(ULBitmap bitmap);
ULExport uint32_t ulBitmapGetRowBytes(ULBitmap bitmap);
ULExport size_t ulBitmapGetSize(ULBitmap bitmap);
ULExport bool ulBitmapOwnsPixels(ULBitmap bitmap);
ULExport bool ulBitmapIsCompressed(ULBitmap bitmap);
ULExport uint32_t ulBitmapMaxDimension(void);
ULExport void* ulBitmapLockPixels(ULBitmap bitmap);
ULExport void ulBitmapUnlockPixels(ULBitmap bitmap);
ULExport void* ulBitmapRawPixels(ULBitmap bitmap);
ULExport bool ulBitmapIsEmpty(ULBitmap bitmap);
ULExport void ulBitmapErase(ULBitmap bitmap);
ULExport void ulBitmapSet(ULBitmap bitmap, ULBitmap source);
ULExport bool ulBitmapDrawBitmap(ULBitmap bitmap, ULIntRect src_rect, ULIntRect dest_rect, ULBitmap src, bool pad_repeat);
ULExport bool ulBitmapWritePNG(ULBitmap bitmap, const char* path);
ULExport bool ulBitmapWritePNGEx(ULBitmap bitmap, const char* path, bool convert_to_rgba, bool convert_to_straight_alpha);
ULExport ULBuffer ulBitmapEncodePNG(ULBitmap bitmap);
ULExport ULBuffer ulBitmapEncodePNGEx(ULBitmap bitmap, bool convert_to_rgba, bool convert_to_straight_alpha);
ULExport bool ulBitmapResample(ULBitmap bitmap, ULBitmap destination, bool high_quality);
ULExport void ulBitmapConvertToStraightAlpha(ULBitmap bitmap);
ULExport void ulBitmapConvertToPremultipliedAlpha(ULBitmap bitmap);
ULExport void ulBitmapSwapRedBlueChannels(ULBitmap bitmap);
ULExport void* ulBufferGetData(ULBuffer buffer);
ULExport size_t ulBufferGetSize(ULBuffer buffer);
ULExport void ulBufferClear(ULBuffer buffer);
ULExport void ulDestroyBuffer(ULBuffer buffer);
ULExport ULBuffer ulCreateBufferFromCopy(const void* data, size_t size);
#ifdef __cplusplus
}
#endif
#endif
