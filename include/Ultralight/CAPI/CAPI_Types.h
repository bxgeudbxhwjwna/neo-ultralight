#ifndef NEO_ULTRALIGHT_CAPI_TYPES_H
#define NEO_ULTRALIGHT_CAPI_TYPES_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
#if defined(_WIN32) && defined(NEO_ULTRALIGHT_BUILD)
#define ULExport __declspec(dllexport)
#elif defined(_WIN32)
#define ULExport __declspec(dllimport)
#else
#define ULExport __attribute__((visibility("default")))
#endif

typedef struct NeoString* ULString;
typedef struct NeoConfig* ULConfig;
typedef struct NeoViewConfig* ULViewConfig;
typedef struct NeoRenderer* ULRenderer;
typedef struct NeoSession* ULSession;
typedef struct NeoView* ULView;
typedef struct NeoBitmap* ULBitmap;
typedef struct NeoSurface* ULSurface;
typedef ULSurface ULBitmapSurface;
typedef struct NeoBuffer* ULBuffer;
typedef struct NeoKeyEvent* ULKeyEvent;
typedef struct NeoMouseEvent* ULMouseEvent;
typedef struct NeoScrollEvent* ULScrollEvent;
typedef void* ULJSContext;
typedef void* ULJSValue;
typedef void* ULJSClass;
typedef void* ULJSAPI;
typedef void* ULJSPromiseResolver;
typedef void* ULClipboardData;
typedef void (*ULUserDataDestroyCallback)(void* user_data);

typedef struct { int left, top, right, bottom; } ULIntRect;
typedef struct { float left, top, right, bottom; } ULRect;
typedef enum { kULColorSpace_SRGB = 0 } ULColorSpace;
typedef enum {
  kULColorFlags_Set = 1 << 0,
  kULColorFlags_Invalid = 1 << 1
} ULColorFlags;
typedef struct {
  float r, g, b, a;
  unsigned char space, flags;
} ULColor;

typedef enum {
  kBitmapFormat_A8_UNORM = 0,
  kBitmapFormat_BGRA8_UNORM_SRGB = 1,
  kBitmapFormat_RG8_UNORM = 2,
  kBitmapFormat_BC1_UNORM = 3,
  kBitmapFormat_BC2_UNORM = 4,
  kBitmapFormat_BC3_UNORM = 5,
  kBitmapFormat_BC7_UNORM = 6,
  kBitmapFormat_RGBA16F = 7,
  kBitmapFormat_RGBA16UI = 8,
  kBitmapFormat_RGBA32F = 9
} ULBitmapFormat;

typedef struct {
  bool is_empty;
  uint32_t width, height, texture_id, texture_width, texture_height;
  ULBitmapFormat texture_format;
  ULRect uv_coords;
  uint32_t render_buffer_id;
} ULRenderTarget;

typedef enum { kFaceWinding_Clockwise = 0, kFaceWinding_CounterClockwise = 1 } ULFaceWinding;
typedef enum { kFontHinting_Smooth = 0, kFontHinting_Normal = 1, kFontHinting_Monochrome = 2, kFontHinting_None = 3 } ULFontHinting;
typedef enum { kFontProfile_Default = 0, kFontProfile_MacOSLike, kFontProfile_WindowsLike, kFontProfile_Light } ULFontProfile;
typedef enum { kFontBlendMode_Profile = 0, kFontBlendMode_GammaCorrected, kFontBlendMode_SRGB } ULFontBlendMode;
typedef enum { kEffectQuality_Low = 0, kEffectQuality_Medium, kEffectQuality_High } ULEffectQuality;
typedef enum { kMemoryProfile_Balanced = 0, kMemoryProfile_LowMemory, kMemoryProfile_Performance } ULMemoryProfile;
typedef enum { kColorScheme_Auto = 0, kColorScheme_Light, kColorScheme_Dark } ULColorScheme;
typedef enum { kClipboardReadPolicy_Deny = 0, kClipboardReadPolicy_AllowForAppContent, kClipboardReadPolicy_Allow } ULClipboardReadPolicy;
typedef enum { kULDiagnosticsLevel_Off = 0, kULDiagnosticsLevel_Warn, kULDiagnosticsLevel_Strict, kULDiagnosticsLevel_Auto } ULDiagnosticsLevel;
typedef enum { kLogLevel_Fatal = 0, kLogLevel_Error, kLogLevel_Warning, kLogLevel_Info, kLogLevel_Debug } ULLogLevel;
typedef enum { kRecycleMode_Lightweight = 0, kRecycleMode_Full } ULRecycleMode;

ULExport bool ulIntRectIsEmpty(ULIntRect rect);
ULExport ULIntRect ulIntRectMakeEmpty(void);
#ifdef __cplusplus
}
#endif
#endif
