#pragma once

#include <Ultralight/Config.h>
#include <Ultralight/Defines.h>
#include <Ultralight/String.h>
#include <Ultralight/platform/Logger.h>
#include <Ultralight/CAPI/CAPI_Config.h>
#include <Ultralight/detail/CHandle.h>

#include <cstdint>

namespace ultralight {

enum class DiagnosticsLevel : uint8_t { Off, Warn, Strict, Auto };
enum class FaceWinding : uint8_t { Clockwise, CounterClockwise };
enum class FontHinting : uint8_t { Smooth, Normal, Monochrome, None };
enum class FontProfile : uint8_t { Default, MacOSLike, WindowsLike, Light };
enum class FontBlendMode : uint8_t { Profile, GammaCorrected, SRGB };
enum class EffectQuality : uint8_t { Low, Medium, High };
enum class MemoryProfile : uint8_t { Balanced, LowMemory, Performance };
enum class MediaProfile : uint8_t { Balanced, LowMemory, Performance };

struct DiagnosticsConfig {
  bool developer_mode = false;
  DiagnosticsLevel javascript = DiagnosticsLevel::Auto;
  DiagnosticsLevel dom = DiagnosticsLevel::Auto;
  LogLevel min_log_level = LogLevel::Info;
};

struct UL_CPP_EXPORT Config {
  String cache_path;
  String resource_path_prefix = "resources/";
  FaceWinding face_winding = FaceWinding::CounterClockwise;
  FontHinting font_hinting = FontHinting::Normal;
  FontProfile font_profile = FontProfile::Default;
  FontBlendMode font_blend_mode = FontBlendMode::Profile;
  double font_gamma = 0.0;
  double font_contrast = -1.0;
  double font_stem_darkening = -1.0;
  double font_embolden = -1.0;
  String user_stylesheet;
  bool force_repaint = false;
  bool enable_photon = true;
  bool enable_photon_text = true;
  uint32_t photon_text_min_px = 16;
  double page_settle_delay = 0.1;
  unsigned page_settle_cycles = 5;
  double page_settle_tick = 0.006;
  double recycle_delay = 0.5;
  bool idle_gc_enabled = true;
  double idle_gc_idle_time = 2.0;
  uint32_t memory_cache_size = 256 * 1024 * 1024;
  uint32_t page_cache_size = 0;
  MemoryProfile memory_profile = MemoryProfile::Balanced;
  uint32_t override_ram_size = 0;
  uint32_t min_large_heap_size = 0;
  uint32_t min_small_heap_size = 1 * 1024 * 1024;
  uint32_t max_heap_size = 0;
  uint32_t num_renderer_threads = 0;
  double max_update_time = 1.0 / 200.0;
  uint32_t bitmap_alignment = 16;
  EffectQuality effect_quality = EffectQuality::Medium;
  bool ignore_ssl_errors = false;
  bool use_system_certificate_store = false;
  bool paint_full_layers = false;
  uint32_t resource_sample_interval = 500;
  DiagnosticsConfig diagnostics;
  MediaProfile media_profile = MediaProfile::Balanced;
};

namespace detail {

class CConfigHandle {
public:
  CConfigHandle() : handle_(ulCreateConfig()) {}
  ~CConfigHandle() { ulDestroyConfig(handle_); }
  CConfigHandle(const CConfigHandle&) = delete;
  CConfigHandle& operator=(const CConfigHandle&) = delete;
  ULConfig get() const { return handle_; }
private:
  ULConfig handle_;
};

inline void ApplyConfig(const Config& source, ULConfig target) {
  if (!target) return;
  ULString value = MakeString(source.cache_path);
  ulConfigSetCachePath(target, value);
  ulDestroyString(value);
  value = MakeString(source.resource_path_prefix);
  ulConfigSetResourcePathPrefix(target, value);
  ulDestroyString(value);
  value = MakeString(source.user_stylesheet);
  ulConfigSetUserStylesheet(target, value);
  ulDestroyString(value);
  ulConfigSetFaceWinding(target, static_cast<ULFaceWinding>(source.face_winding));
  ulConfigSetFontHinting(target, static_cast<ULFontHinting>(source.font_hinting));
  ulConfigSetFontProfile(target, static_cast<ULFontProfile>(source.font_profile));
  ulConfigSetFontBlendMode(target, static_cast<ULFontBlendMode>(source.font_blend_mode));
  ulConfigSetFontGamma(target, source.font_gamma);
  ulConfigSetFontContrast(target, source.font_contrast);
  ulConfigSetFontStemDarkening(target, source.font_stem_darkening);
  ulConfigSetFontEmbolden(target, source.font_embolden);
  ulConfigSetForceRepaint(target, source.force_repaint);
  ulConfigSetEnablePhoton(target, source.enable_photon);
  ulConfigSetEnablePhotonText(target, source.enable_photon_text);
  ulConfigSetPhotonTextMinPx(target, source.photon_text_min_px);
  ulConfigSetPageSettleDelay(target, source.page_settle_delay);
  ulConfigSetPageSettleCycles(target, source.page_settle_cycles);
  ulConfigSetPageSettleTick(target, source.page_settle_tick);
  ulConfigSetRecycleDelay(target, source.recycle_delay);
  ulConfigSetIdleGCEnabled(target, source.idle_gc_enabled);
  ulConfigSetIdleGCIdleTime(target, source.idle_gc_idle_time);
  ulConfigSetMemoryCacheSize(target, source.memory_cache_size);
  ulConfigSetPageCacheSize(target, source.page_cache_size);
  ulConfigSetMemoryProfile(target, static_cast<ULMemoryProfile>(source.memory_profile));
  ulConfigSetOverrideRAMSize(target, source.override_ram_size);
  ulConfigSetMinLargeHeapSize(target, source.min_large_heap_size);
  ulConfigSetMinSmallHeapSize(target, source.min_small_heap_size);
  ulConfigSetMaxHeapSize(target, source.max_heap_size);
  ulConfigSetNumRendererThreads(target, source.num_renderer_threads);
  ulConfigSetMaxUpdateTime(target, source.max_update_time);
  ulConfigSetBitmapAlignment(target, source.bitmap_alignment);
  ulConfigSetEffectQuality(target, static_cast<ULEffectQuality>(source.effect_quality));
  ulConfigSetIgnoreSSLErrors(target, source.ignore_ssl_errors);
  ulConfigSetUseSystemCertificateStore(target, source.use_system_certificate_store);
  ulConfigSetPaintFullLayers(target, source.paint_full_layers);
  ulConfigSetResourceSampleInterval(target, source.resource_sample_interval);
  ulConfigSetDeveloperMode(target, source.diagnostics.developer_mode);
  ulConfigSetJavaScriptDiagnostics(target, static_cast<ULDiagnosticsLevel>(source.diagnostics.javascript));
  ulConfigSetDOMDiagnostics(target, static_cast<ULDiagnosticsLevel>(source.diagnostics.dom));
  ulConfigSetMinLogLevel(target, static_cast<ULLogLevel>(source.diagnostics.min_log_level));
}

} // namespace detail
} // namespace ultralight
