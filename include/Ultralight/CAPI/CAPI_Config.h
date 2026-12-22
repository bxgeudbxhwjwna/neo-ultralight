#ifndef NEO_ULTRALIGHT_CAPI_CONFIG_H
#define NEO_ULTRALIGHT_CAPI_CONFIG_H
#include "CAPI_Types.h"
#ifdef __cplusplus
extern "C" {
#endif
ULExport ULConfig ulCreateConfig(void);
ULExport void ulDestroyConfig(ULConfig config);
#define NEO_CONFIG_SETTERS(X) \
 X(CachePath, ULString) X(ResourcePathPrefix, ULString) X(UserStylesheet, ULString) \
 X(FaceWinding, ULFaceWinding) X(FontHinting, ULFontHinting) X(FontProfile, ULFontProfile) \
 X(FontBlendMode, ULFontBlendMode) X(FontGamma, double) X(FontContrast, double) \
 X(FontStemDarkening, double) X(FontEmbolden, double) X(ForceRepaint, bool) \
 X(EnablePhoton, bool) X(EnablePhotonText, bool) X(PhotonTextMinPx, uint32_t) \
 X(PageSettleDelay, double) X(PageSettleCycles, uint32_t) X(PageSettleTick, double) \
 X(RecycleDelay, double) X(IdleGCEnabled, bool) X(IdleGCIdleTime, double) \
 X(MemoryCacheSize, uint32_t) X(PageCacheSize, uint32_t) X(MemoryProfile, ULMemoryProfile) \
 X(OverrideRAMSize, uint32_t) X(MinLargeHeapSize, uint32_t) X(MinSmallHeapSize, uint32_t) \
 X(MaxHeapSize, uint32_t) X(NumRendererThreads, uint32_t) X(MaxUpdateTime, double) \
 X(BitmapAlignment, uint32_t) X(EffectQuality, ULEffectQuality) X(IgnoreSSLErrors, bool) \
 X(UseSystemCertificateStore, bool) X(PaintFullLayers, bool) X(ResourceSampleInterval, uint32_t) \
 X(DeveloperMode, bool) X(JavaScriptDiagnostics, ULDiagnosticsLevel) X(DOMDiagnostics, ULDiagnosticsLevel) \
 X(MinLogLevel, ULLogLevel)
#define NEO_DECLARE_CONFIG_SETTER(name, type) ULExport void ulConfigSet##name(ULConfig config, type value);
NEO_CONFIG_SETTERS(NEO_DECLARE_CONFIG_SETTER)
#undef NEO_DECLARE_CONFIG_SETTER

ULExport ULViewConfig ulCreateViewConfig(void);
ULExport void ulDestroyViewConfig(ULViewConfig config);
#define NEO_VIEW_CONFIG_SETTERS(X) \
 X(IsAccelerated, bool) X(IsTransparent, bool) X(InitialDeviceScale, double) X(InitialFocus, bool) \
 X(EnableImages, bool) X(EnableJavaScript, bool) X(FontFamilyStandard, ULString) \
 X(FontFamilyFixed, ULString) X(FontFamilySerif, ULString) X(FontFamilySansSerif, ULString) \
 X(FontFamilyCursive, ULString) X(FontFamilyFantasy, ULString) X(FontFamilyPictograph, ULString) \
 X(UserAgent, ULString) X(DisplayId, uint32_t) X(BackgroundColor, ULColor) \
 X(PreferredColorScheme, ULColorScheme) X(ClipboardReadPolicy, ULClipboardReadPolicy) \
 X(MatchNativeEditingBehavior, bool) X(FontSizeDefault, uint32_t) X(FontSizeFixed, uint32_t) \
 X(EnableCompositor, bool) X(EnableCompositorDebugInfo, bool) X(EnableCanvasFilters, bool) \
 X(EnableHiddenTimerThrottling, bool) X(MaxRenderFps, uint32_t) \
 X(JavaScriptCanOpenWindowsAutomatically, bool) X(AllowUniversalAccessFromFileURLs, bool)
#define NEO_DECLARE_VIEW_CONFIG_SETTER(name, type) ULExport void ulViewConfigSet##name(ULViewConfig config, type value);
NEO_VIEW_CONFIG_SETTERS(NEO_DECLARE_VIEW_CONFIG_SETTER)
#undef NEO_DECLARE_VIEW_CONFIG_SETTER
#ifdef __cplusplus
}
#endif
#endif
