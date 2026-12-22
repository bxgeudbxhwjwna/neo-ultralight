//! Renderer and per-view configuration. No frame pacing is imposed by the engine.
use crate::string::{owned_string, string};
use crate::types::{ULColor, ULConfig, ULString, ULViewConfig};

#[derive(Clone)]
pub struct Config {
    pub cache_path: String,
    pub resource_path_prefix: String,
    pub user_stylesheet: String,
    pub face_winding: i32,
    pub font_hinting: i32,
    pub font_profile: i32,
    pub font_blend_mode: i32,
    pub font_gamma: f64,
    pub font_contrast: f64,
    pub font_stem_darkening: f64,
    pub font_embolden: f64,
    pub force_repaint: bool,
    pub enable_photon: bool,
    pub enable_photon_text: bool,
    pub photon_text_min_px: u32,
    pub page_settle_delay: f64,
    pub page_settle_cycles: u32,
    pub page_settle_tick: f64,
    pub recycle_delay: f64,
    pub idle_gc_enabled: bool,
    pub idle_gc_idle_time: f64,
    pub memory_cache_size: u32,
    pub page_cache_size: u32,
    pub memory_profile: i32,
    pub override_ram_size: u32,
    pub min_large_heap_size: u32,
    pub min_small_heap_size: u32,
    pub max_heap_size: u32,
    pub num_renderer_threads: u32,
    pub max_update_time: f64,
    pub bitmap_alignment: u32,
    pub effect_quality: i32,
    pub ignore_ssl_errors: bool,
    pub use_system_certificate_store: bool,
    pub paint_full_layers: bool,
    pub resource_sample_interval: u32,
    pub developer_mode: bool,
    pub javascript_diagnostics: i32,
    pub dom_diagnostics: i32,
    pub min_log_level: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            cache_path: String::new(),
            resource_path_prefix: "resources/".into(),
            user_stylesheet: String::new(),
            face_winding: 1,
            font_hinting: 1,
            font_profile: 0,
            font_blend_mode: 0,
            font_gamma: 0.0,
            font_contrast: -1.0,
            font_stem_darkening: -1.0,
            font_embolden: -1.0,
            force_repaint: false,
            enable_photon: true,
            enable_photon_text: true,
            photon_text_min_px: 16,
            page_settle_delay: 0.1,
            page_settle_cycles: 5,
            page_settle_tick: 0.006,
            recycle_delay: 0.5,
            idle_gc_enabled: true,
            idle_gc_idle_time: 2.0,
            memory_cache_size: 64 * 1024 * 1024,
            page_cache_size: 0,
            memory_profile: 0,
            override_ram_size: 0,
            min_large_heap_size: 0,
            min_small_heap_size: 1024 * 1024,
            max_heap_size: 0,
            num_renderer_threads: 0,
            max_update_time: 1.0 / 200.0,
            bitmap_alignment: 16,
            effect_quality: 1,
            ignore_ssl_errors: false,
            use_system_certificate_store: false,
            paint_full_layers: false,
            resource_sample_interval: 500,
            developer_mode: false,
            javascript_diagnostics: 3,
            dom_diagnostics: 3,
            min_log_level: 3,
        }
    }
}

#[derive(Clone)]
pub struct ViewConfig {
    pub is_accelerated: bool,
    pub is_transparent: bool,
    pub initial_device_scale: f64,
    pub initial_focus: bool,
    pub enable_images: bool,
    pub enable_javascript: bool,
    pub font_family_standard: String,
    pub font_family_fixed: String,
    pub font_family_serif: String,
    pub font_family_sans_serif: String,
    pub font_family_cursive: String,
    pub font_family_fantasy: String,
    pub font_family_pictograph: String,
    pub user_agent: String,
    pub display_id: u32,
    pub background_color: ULColor,
    pub preferred_color_scheme: i32,
    pub clipboard_read_policy: i32,
    pub match_native_editing_behavior: bool,
    pub font_size_default: u32,
    pub font_size_fixed: u32,
    pub enable_compositor: bool,
    pub enable_compositor_debug_info: bool,
    pub enable_canvas_filters: bool,
    pub enable_hidden_timer_throttling: bool,
    pub max_render_fps: u32,
    pub javascript_can_open_windows_automatically: bool,
    pub allow_universal_access_from_file_urls: bool,
}

impl Default for ViewConfig {
    fn default() -> Self {
        Self {
            is_accelerated: false,
            is_transparent: false,
            initial_device_scale: 1.0,
            initial_focus: true,
            enable_images: true,
            enable_javascript: true,
            font_family_standard: "Arial".into(),
            font_family_fixed: "Courier New".into(),
            font_family_serif: "Times New Roman".into(),
            font_family_sans_serif: "Arial".into(),
            font_family_cursive: "Comic Sans MS".into(),
            font_family_fantasy: "Impact".into(),
            font_family_pictograph: "Segoe UI Emoji".into(),
            user_agent: String::new(),
            display_id: 0,
            background_color: ULColor {
                red: 255,
                green: 255,
                blue: 255,
                alpha: 255,
            },
            preferred_color_scheme: 0,
            clipboard_read_policy: 1,
            match_native_editing_behavior: false,
            font_size_default: 16,
            font_size_fixed: 13,
            enable_compositor: false,
            enable_compositor_debug_info: false,
            enable_canvas_filters: true,
            enable_hidden_timer_throttling: true,
            max_render_fps: 0,
            javascript_can_open_windows_automatically: false,
            allow_universal_access_from_file_urls: false,
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ulCreateConfig() -> ULConfig {
    Box::into_raw(Box::new(Config::default()))
}
/// # Safety
/// `config` must be owned and not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyConfig(config: ULConfig) {
    if !config.is_null() {
        drop(unsafe { Box::from_raw(config) });
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn ulCreateViewConfig() -> ULViewConfig {
    Box::into_raw(Box::new(ViewConfig::default()))
}
/// # Safety
/// `config` must be owned and not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyViewConfig(config: ULViewConfig) {
    if !config.is_null() {
        drop(unsafe { Box::from_raw(config) });
    }
}

macro_rules! config_setters {
    ($(($name:ident, $field:ident, $ty:ty, $convert:expr)),* $(,)?) => {$ (
        #[unsafe(no_mangle)]
        pub extern "C" fn $name(config: ULConfig, value: $ty) {
            // SAFETY: API callers must provide a live mutable config.
            if let Some(config) = unsafe { config.as_mut() } { config.$field = ($convert)(value); }
        }
    )* };
}
config_setters! {
    (ulConfigSetCachePath, cache_path, ULString, string),
    (ulConfigSetResourcePathPrefix, resource_path_prefix, ULString, string),
    (ulConfigSetUserStylesheet, user_stylesheet, ULString, string),
    (ulConfigSetFaceWinding, face_winding, i32, |v| v),
    (ulConfigSetFontHinting, font_hinting, i32, |v| v),
    (ulConfigSetFontProfile, font_profile, i32, |v| v),
    (ulConfigSetFontBlendMode, font_blend_mode, i32, |v| v),
    (ulConfigSetFontGamma, font_gamma, f64, |v| v),
    (ulConfigSetFontContrast, font_contrast, f64, |v| v),
    (ulConfigSetFontStemDarkening, font_stem_darkening, f64, |v| v),
    (ulConfigSetFontEmbolden, font_embolden, f64, |v| v),
    (ulConfigSetForceRepaint, force_repaint, bool, |v| v),
    (ulConfigSetEnablePhoton, enable_photon, bool, |v| v),
    (ulConfigSetEnablePhotonText, enable_photon_text, bool, |v| v),
    (ulConfigSetPhotonTextMinPx, photon_text_min_px, u32, |v| v),
    (ulConfigSetPageSettleDelay, page_settle_delay, f64, |v: f64| v.max(0.0)),
    (ulConfigSetPageSettleCycles, page_settle_cycles, u32, |v| v),
    (ulConfigSetPageSettleTick, page_settle_tick, f64, |v: f64| v.max(0.0)),
    (ulConfigSetRecycleDelay, recycle_delay, f64, |v: f64| v.max(0.0)),
    (ulConfigSetIdleGCEnabled, idle_gc_enabled, bool, |v| v),
    (ulConfigSetIdleGCIdleTime, idle_gc_idle_time, f64, |v: f64| v.max(0.0)),
    (ulConfigSetMemoryCacheSize, memory_cache_size, u32, |v| v),
    (ulConfigSetPageCacheSize, page_cache_size, u32, |v| v),
    (ulConfigSetMemoryProfile, memory_profile, i32, |v| v),
    (ulConfigSetOverrideRAMSize, override_ram_size, u32, |v| v),
    (ulConfigSetMinLargeHeapSize, min_large_heap_size, u32, |v| v),
    (ulConfigSetMinSmallHeapSize, min_small_heap_size, u32, |v| v),
    (ulConfigSetMaxHeapSize, max_heap_size, u32, |v| v),
    (ulConfigSetNumRendererThreads, num_renderer_threads, u32, |v| v),
    (ulConfigSetMaxUpdateTime, max_update_time, f64, |v: f64| v.max(0.0)),
    (ulConfigSetBitmapAlignment, bitmap_alignment, u32, |v| v),
    (ulConfigSetEffectQuality, effect_quality, i32, |v| v),
    (ulConfigSetIgnoreSSLErrors, ignore_ssl_errors, bool, |v| v),
    (ulConfigSetUseSystemCertificateStore, use_system_certificate_store, bool, |v| v),
    (ulConfigSetPaintFullLayers, paint_full_layers, bool, |v| v),
    (ulConfigSetResourceSampleInterval, resource_sample_interval, u32, |v| v),
    (ulConfigSetDeveloperMode, developer_mode, bool, |v| v),
    (ulConfigSetJavaScriptDiagnostics, javascript_diagnostics, i32, |v| v),
    (ulConfigSetDOMDiagnostics, dom_diagnostics, i32, |v| v),
    (ulConfigSetMinLogLevel, min_log_level, i32, |v| v),
}
macro_rules! view_config_setters {
    ($(($name:ident, $field:ident, $ty:ty, $convert:expr)),* $(,)?) => {$ (
        #[unsafe(no_mangle)]
        pub extern "C" fn $name(config: ULViewConfig, value: $ty) {
            // SAFETY: API callers must provide a live mutable config.
            if let Some(config) = unsafe { config.as_mut() } { config.$field = ($convert)(value); }
        }
    )* };
}
view_config_setters! {
    (ulViewConfigSetIsAccelerated, is_accelerated, bool, |v| v),
    (ulViewConfigSetIsTransparent, is_transparent, bool, |v| v),
    (ulViewConfigSetInitialDeviceScale, initial_device_scale, f64, |v: f64| if v.is_finite() && v > 0.0 { v } else { 1.0 }),
    (ulViewConfigSetInitialFocus, initial_focus, bool, |v| v),
    (ulViewConfigSetEnableImages, enable_images, bool, |v| v),
    (ulViewConfigSetEnableJavaScript, enable_javascript, bool, |v| v),
    (ulViewConfigSetFontFamilyStandard, font_family_standard, ULString, string),
    (ulViewConfigSetFontFamilyFixed, font_family_fixed, ULString, string),
    (ulViewConfigSetFontFamilySerif, font_family_serif, ULString, string),
    (ulViewConfigSetFontFamilySansSerif, font_family_sans_serif, ULString, string),
    (ulViewConfigSetFontFamilyCursive, font_family_cursive, ULString, string),
    (ulViewConfigSetFontFamilyFantasy, font_family_fantasy, ULString, string),
    (ulViewConfigSetFontFamilyPictograph, font_family_pictograph, ULString, string),
    (ulViewConfigSetUserAgent, user_agent, ULString, string),
    (ulViewConfigSetDisplayId, display_id, u32, |v| v),
    (ulViewConfigSetBackgroundColor, background_color, ULColor, |v| v),
    (ulViewConfigSetPreferredColorScheme, preferred_color_scheme, i32, |v| v),
    (ulViewConfigSetClipboardReadPolicy, clipboard_read_policy, i32, |v| v),
    (ulViewConfigSetMatchNativeEditingBehavior, match_native_editing_behavior, bool, |v| v),
    (ulViewConfigSetFontSizeDefault, font_size_default, u32, |v: u32| v.clamp(1, 512)),
    (ulViewConfigSetFontSizeFixed, font_size_fixed, u32, |v: u32| v.clamp(1, 512)),
    (ulViewConfigSetEnableCompositor, enable_compositor, bool, |v| v),
    (ulViewConfigSetEnableCompositorDebugInfo, enable_compositor_debug_info, bool, |v| v),
    (ulViewConfigSetEnableCanvasFilters, enable_canvas_filters, bool, |v| v),
    (ulViewConfigSetEnableHiddenTimerThrottling, enable_hidden_timer_throttling, bool, |v| v),
    (ulViewConfigSetMaxRenderFps, max_render_fps, u32, |v| v),
    (ulViewConfigSetJavaScriptCanOpenWindowsAutomatically, javascript_can_open_windows_automatically, bool, |v| v),
    (ulViewConfigSetAllowUniversalAccessFromFileURLs, allow_universal_access_from_file_urls, bool, |v| v),
}

#[unsafe(no_mangle)]
pub extern "C" fn ulIntRectIsEmpty(rect: crate::types::ULIntRect) -> bool {
    rect.is_empty()
}
#[unsafe(no_mangle)]
pub extern "C" fn ulIntRectMakeEmpty() -> crate::types::ULIntRect {
    crate::types::ULIntRect::empty()
}

#[allow(dead_code)]
fn _owned_string_type_check() -> ULString {
    owned_string("")
}
