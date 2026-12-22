#include <Ultralight/CAPI/CAPI_String.h>
#include <Ultralight/CAPI/CAPI_Config.h>
#include <Ultralight/CAPI/CAPI_Bitmap.h>
#include <Ultralight/CAPI/CAPI_Surface.h>
#include <assert.h>
#include <string.h>

int main(void) {
  ULString text = ulCreateStringUTF8("hello", 5);
  assert(text && ulStringGetLength(text) == 5 && strcmp(ulStringGetData(text), "hello") == 0);
  ulDestroyString(text);

  ULConfig config = ulCreateConfig();
  ULString path = ulCreateString("cache");
  ulConfigSetCachePath(config, path);
  ulConfigSetBitmapAlignment(config, 16);
  ulDestroyString(path);
  ulDestroyConfig(config);

  ULViewConfig view_config = ulCreateViewConfig();
  ulViewConfigSetIsTransparent(view_config, true);
  ulViewConfigSetMaxRenderFps(view_config, 0);
  ulDestroyViewConfig(view_config);

  ULBitmap bitmap = ulCreateBitmap(4, 2, kBitmapFormat_BGRA8_UNORM_SRGB);
  assert(bitmap && ulBitmapGetBpp(bitmap) == 4 && ulBitmapGetSize(bitmap) == 32);
  unsigned char* pixels = (unsigned char*)ulBitmapLockPixels(bitmap);
  pixels[0] = 1; pixels[1] = 2; pixels[2] = 3; pixels[3] = 255;
  ulBitmapUnlockPixels(bitmap);
  ULBuffer png = ulBitmapEncodePNG(bitmap);
  assert(png && ulBufferGetSize(png) > 50);
  ulDestroyBuffer(png);
  ulDestroyBitmap(bitmap);
  return 0;
}
