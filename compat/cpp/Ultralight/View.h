#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/RefPtr.h>
#include <Ultralight/String.h>
#include <Ultralight/Listener.h>
#include <Ultralight/KeyEvent.h>
#include <Ultralight/MouseEvent.h>
#include <Ultralight/ScrollEvent.h>
#include <Ultralight/RenderTarget.h>
#include <Ultralight/platform/Surface.h>
#include <Ultralight/CAPI/CAPI_Config.h>
#include <Ultralight/CAPI/CAPI_String.h>
#include <Ultralight/CAPI/CAPI_JavaScript.h>
#include <Ultralight/detail/CHandle.h>

struct JSContext { virtual ~JSContext() = default; virtual void AddRef() = 0; virtual void Release() = 0; };

#include <atomic>
#include <cstdint>
#include <exception>
#include <memory>
#include <utility>
#include <vector>

namespace ultralight {

#ifndef ULTRALIGHT_USER_AGENT
#define ULTRALIGHT_USER_AGENT "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Ultralight/2.0"
#endif

enum class ColorScheme : uint8_t { Auto = 0, Light = 1, Dark = 2 };
enum class ClipboardReadPolicy : uint8_t { Deny = 0, AllowForAppContent = 1, Allow = 2 };

struct UL_CPP_EXPORT Color {
  float r = 0.0f, g = 0.0f, b = 0.0f, a = 0.0f;
  uint8_t space = 0;
  uint8_t flags = 0;
  Color() = default;
  Color(float red, float green, float blue, float alpha)
      : r(red), g(green), b(blue), a(alpha), flags(1) {}
  explicit Color(const ULColor& value)
      : r(value.r), g(value.g), b(value.b), a(value.a), space(value.space), flags(value.flags) {}
  ULColor native() const { return {r, g, b, a, space, flags}; }
};

struct UL_CPP_EXPORT ViewConfig {
  uint32_t display_id = 0;
  bool is_accelerated = false;
  double initial_device_scale = 1.0;
  bool is_transparent = false;
  Color background_color;
  ColorScheme preferred_color_scheme = ColorScheme::Auto;
  bool initial_focus = true;
  bool enable_images = true;
  bool enable_javascript = true;
  bool enable_compositor = true;
  bool enable_compositor_debug_info = false;
  bool enable_canvas_filters = true;
  bool match_native_editing_behavior = false;
  ClipboardReadPolicy clipboard_read_policy = ClipboardReadPolicy::AllowForAppContent;
  bool enable_hidden_timer_throttling = false;
  uint32_t max_render_fps = 0;
  bool javascript_can_open_windows_automatically = false;
  bool allow_universal_access_from_file_urls = true;
  String font_family_standard = "Times New Roman";
  String font_family_fixed = "Courier New";
  String font_family_serif = "Times New Roman";
  String font_family_sans_serif = "Arial";
  String font_family_cursive = "Comic Sans MS";
  String font_family_fantasy = "Impact";
  String font_family_pictograph = "";
  uint32_t font_size_default = 16;
  uint32_t font_size_fixed = 13;
  String user_agent = ULTRALIGHT_USER_AGENT;
};

using DownloadId = uint32_t;
class Editor;
class DownloadListener;
class EditorListener;
class NetworkListener;

namespace detail {

class CView;

// A C callback may be invoked by Rust. C++ exceptions must never unwind
// through that foreign frame, but JNI relies on receiving listener failures.
// Save them in the bridge and rethrow after the originating C++ call returns.
struct CallbackState {
  std::exception_ptr pending;

  template<typename R, typename F>
  R Guard(R fallback, F&& callback) noexcept {
    try {
      return callback();
    } catch (...) {
      if (!pending) pending = std::current_exception();
      return fallback;
    }
  }

  void Rethrow() {
    if (pending) {
      auto error = std::exchange(pending, nullptr);
      std::rethrow_exception(error);
    }
  }
};

class CViewConfigHandle {
public:
  CViewConfigHandle() : handle_(ulCreateViewConfig()) {}
  ~CViewConfigHandle() { ulDestroyViewConfig(handle_); }
  CViewConfigHandle(const CViewConfigHandle&) = delete;
  CViewConfigHandle& operator=(const CViewConfigHandle&) = delete;
  ULViewConfig get() const { return handle_; }
private:
  ULViewConfig handle_;
};

inline void SetViewConfigString(ULViewConfig target, const String& source,
                                void (*setter)(ULViewConfig, ULString)) {
  ULString value = MakeString(source);
  setter(target, value);
  ulDestroyString(value);
}

inline void ApplyViewConfig(const ViewConfig& source, ULViewConfig target) {
  if (!target) return;
  ulViewConfigSetIsAccelerated(target, source.is_accelerated);
  ulViewConfigSetIsTransparent(target, source.is_transparent);
  ulViewConfigSetInitialDeviceScale(target, source.initial_device_scale);
  ulViewConfigSetInitialFocus(target, source.initial_focus);
  ulViewConfigSetEnableImages(target, source.enable_images);
  ulViewConfigSetEnableJavaScript(target, source.enable_javascript);
  SetViewConfigString(target, source.font_family_standard, ulViewConfigSetFontFamilyStandard);
  SetViewConfigString(target, source.font_family_fixed, ulViewConfigSetFontFamilyFixed);
  SetViewConfigString(target, source.font_family_serif, ulViewConfigSetFontFamilySerif);
  SetViewConfigString(target, source.font_family_sans_serif, ulViewConfigSetFontFamilySansSerif);
  SetViewConfigString(target, source.font_family_cursive, ulViewConfigSetFontFamilyCursive);
  SetViewConfigString(target, source.font_family_fantasy, ulViewConfigSetFontFamilyFantasy);
  SetViewConfigString(target, source.font_family_pictograph, ulViewConfigSetFontFamilyPictograph);
  SetViewConfigString(target, source.user_agent, ulViewConfigSetUserAgent);
  ulViewConfigSetDisplayId(target, source.display_id);
  ulViewConfigSetBackgroundColor(target, source.background_color.native());
  ulViewConfigSetPreferredColorScheme(target, static_cast<ULColorScheme>(source.preferred_color_scheme));
  ulViewConfigSetClipboardReadPolicy(target, static_cast<ULClipboardReadPolicy>(source.clipboard_read_policy));
  ulViewConfigSetMatchNativeEditingBehavior(target, source.match_native_editing_behavior);
  ulViewConfigSetFontSizeDefault(target, source.font_size_default);
  ulViewConfigSetFontSizeFixed(target, source.font_size_fixed);
  ulViewConfigSetEnableCompositor(target, source.enable_compositor);
  ulViewConfigSetEnableCompositorDebugInfo(target, source.enable_compositor_debug_info);
  ulViewConfigSetEnableCanvasFilters(target, source.enable_canvas_filters);
  ulViewConfigSetEnableHiddenTimerThrottling(target, source.enable_hidden_timer_throttling);
  ulViewConfigSetMaxRenderFps(target, source.max_render_fps);
  ulViewConfigSetJavaScriptCanOpenWindowsAutomatically(target, source.javascript_can_open_windows_automatically);
  ulViewConfigSetAllowUniversalAccessFromFileURLs(target, source.allow_universal_access_from_file_urls);
}

extern "C" {
typedef void (*ULViewLoadCallback)(void*, ULView, uint64_t, bool, ULString);
typedef void (*ULViewTextCallback)(void*, ULView, ULString);
typedef void (*ULViewCallback)(void*, ULView);
typedef void (*ULViewCursorCallback)(void*, ULView, int);
typedef void (*ULViewConsoleCallback)(void*, ULView, int, int, ULString, uint32_t, uint32_t, ULString);
typedef ULView (*ULViewChildCallback)(void*, ULView, ULString, ULString, bool, ULIntRect);
typedef ULView (*ULViewInspectorCallback)(void*, ULView, bool, ULString);
typedef void (*ULViewFailCallback)(void*, ULView, uint64_t, bool, ULString, ULString, ULString, int);

// Event creation functions are declared here with their actual C signatures.
ULExport ULKeyEvent ulCreateKeyEvent(int type, unsigned modifiers, int virtual_key_code,
  int native_key_code, ULString text, ULString unmodified_text, bool is_keypad,
  bool is_auto_repeat, bool is_system_key);
ULExport void ulDestroyKeyEvent(ULKeyEvent event);
ULExport ULMouseEvent ulCreateMouseEvent(int type, int x, int y, int button);
ULExport void ulDestroyMouseEvent(ULMouseEvent event);
ULExport ULScrollEvent ulCreateScrollEvent(int type, int delta_x, int delta_y, int x, int y);
ULExport void ulDestroyScrollEvent(ULScrollEvent event);

ULExport ULString ulViewGetURL(ULView);
ULExport ULString ulViewGetTitle(ULView);
ULExport uint32_t ulViewGetWidth(ULView);
ULExport uint32_t ulViewGetHeight(ULView);
ULExport uint32_t ulViewGetDisplayId(ULView);
ULExport void ulViewSetDisplayId(ULView, uint32_t);
ULExport double ulViewGetDeviceScale(ULView);
ULExport void ulViewSetDeviceScale(ULView, double);
ULExport bool ulViewIsAccelerated(ULView);
ULExport bool ulViewIsTransparent(ULView);
ULExport bool ulViewIsLoading(ULView);
ULExport bool ulViewIsSettled(ULView);
ULExport ULRenderTarget ulViewGetRenderTarget(ULView);
ULExport ULSurface ulViewGetSurface(ULView);
ULExport void ulViewLoadHTMLWithParams(ULView, ULString, ULString, bool);
ULExport void ulViewLoadURL(ULView, ULString);
ULExport void ulViewResize(ULView, uint32_t, uint32_t);
ULExport void ulViewResizeWithScale(ULView, uint32_t, uint32_t, double);
ULExport void ulDestroyView(ULView);
ULExport void* ulViewLockJSContextWithFrame(ULView, ULString);
ULExport void ulViewUnlockJSContext(ULView);
ULExport void ulViewUnlockJSContextWithFrame(ULView, ULString);
ULExport ULJSContext ulViewGetJSContext(ULView);
ULExport void* ulViewJavaScriptVMWithFrame(ULView, ULString);
ULExport ULString ulViewEvaluateScriptWithFrame(ULView, ULString, ULString*, ULString);
ULExport bool ulViewCanGoBack(ULView);
ULExport bool ulViewCanGoForward(ULView);
ULExport void ulViewGoBack(ULView);
ULExport void ulViewGoForward(ULView);
ULExport void ulViewGoToHistoryOffset(ULView, int);
ULExport void ulViewReload(ULView);
ULExport void ulViewStop(ULView);
ULExport void ulViewFocus(ULView);
ULExport void ulViewUnfocus(ULView);
ULExport bool ulViewHasFocus(ULView);
ULExport bool ulViewHasInputFocus(ULView);
ULExport void ulViewFireKeyEvent(ULView, ULKeyEvent);
ULExport void ulViewFireMouseEvent(ULView, ULMouseEvent);
ULExport void ulViewFireScrollEvent(ULView, ULScrollEvent);
ULExport void ulViewSetNeedsPaint(ULView, bool);
ULExport bool ulViewGetNeedsPaint(ULView);
ULExport void ulViewCreateLocalInspectorView(ULView);
ULExport void ulViewSetCompositorDebugInfoEnabled(ULView, bool);
ULExport bool ulViewGetCompositorDebugInfoEnabled(ULView);
ULExport void ulViewSetVisible(ULView, bool);
ULExport bool ulViewIsVisible(ULView);
ULExport void ulViewSetMaxRenderFps(ULView, uint32_t);
ULExport uint32_t ulViewGetMaxRenderFps(ULView);
ULExport void ulViewSetPreferredColorScheme(ULView, int);
ULExport int ulViewGetPreferredColorScheme(ULView);
ULExport void ulViewCancelDownload(ULView, uint32_t);

ULExport void ulViewSetChangeTitleCallback(ULView, ULViewTextCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetChangeURLCallback(ULView, ULViewTextCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetChangeTooltipCallback(ULView, ULViewTextCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetChangeCursorCallback(ULView, ULViewCursorCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetAddConsoleMessageCallback(ULView, ULViewConsoleCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetCreateChildViewCallback(ULView, ULViewChildCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetCreateInspectorViewCallback(ULView, ULViewInspectorCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetRequestCloseCallback(ULView, ULViewCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetBeginLoadingCallback(ULView, ULViewLoadCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetFinishLoadingCallback(ULView, ULViewLoadCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetFailLoadingCallback(ULView, ULViewFailCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetWindowObjectReadyCallback(ULView, ULViewLoadCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetDOMReadyCallback(ULView, ULViewLoadCallback, void*, ULUserDataDestroyCallback);
ULExport void ulViewSetUpdateHistoryCallback(ULView, ULViewCallback, void*, ULUserDataDestroyCallback);
} // extern "C"

class ViewListenerBridge {
public:
  ViewListenerBridge(CView* owner, ViewListener* listener) : owner(owner), listener(listener) {}
  CView* owner;
  ViewListener* listener;
  CallbackState state;
  std::vector<RefPtr<View>> retained_children;
  static void Destroy(void* data) { delete static_cast<ViewListenerBridge*>(data); }
  static void Title(void* data, ULView view, ULString value) {
    auto* bridge = static_cast<ViewListenerBridge*>(data);
    bridge->state.Guard(false, [&] {
      bridge->listener->OnChangeTitle(FromNativeView(view), FromBorrowedString(value));
      return true;
    });
  }
  static void URL(void* data, ULView view, ULString value) {
    auto* bridge = static_cast<ViewListenerBridge*>(data);
    bridge->state.Guard(false, [&] {
      bridge->listener->OnChangeURL(FromNativeView(view), FromBorrowedString(value));
      return true;
    });
  }
  static void Tooltip(void* data, ULView view, ULString value) {
    auto* bridge = static_cast<ViewListenerBridge*>(data);
    bridge->state.Guard(false, [&] {
      bridge->listener->OnChangeTooltip(FromNativeView(view), FromBorrowedString(value));
      return true;
    });
  }
  static void Cursor(void* data, ULView view, int value) {
    auto* bridge = static_cast<ViewListenerBridge*>(data);
    bridge->state.Guard(false, [&] {
      bridge->listener->OnChangeCursor(FromNativeView(view), static_cast<ultralight::Cursor>(value));
      return true;
    });
  }
  static ULView CreateChild(void* data, ULView view, ULString opener, ULString target,
                            bool popup, ULIntRect rect);
  static ULView CreateInspector(void* data, ULView view, bool local, ULString url);
  static void Close(void* data, ULView view) {
    auto* bridge = static_cast<ViewListenerBridge*>(data);
    bridge->state.Guard(false, [&] {
      bridge->listener->OnRequestClose(FromNativeView(view));
      return true;
    });
  }
  static void Console(void* data, ULView view, int source, int type, ULString message,
                      uint32_t line, uint32_t column, ULString source_id) {
    class Message final : public ConsoleMessage {
    public:
      Message(int source, int type, ULString message, uint32_t line, uint32_t column,
              ULString source_id)
          : source_(static_cast<MessageSource>(source)), type_(static_cast<MessageType>(type)),
            message_(FromBorrowedString(message)), line_(line), column_(column),
            source_id_(FromBorrowedString(source_id)) {}
      MessageSource source() const override { return source_; }
      MessageType type() const override { return type_; }
      MessageLevel level() const override { return level_; }
      String message() const override { return message_; }
      uint32_t line_number() const override { return line_; }
      uint32_t column_number() const override { return column_; }
      String source_id() const override { return source_id_; }
      JSContextRef argument_context() const override { return nullptr; }
      uint32_t num_arguments() const override { return 0; }
      JSValueRef argument_at(uint32_t) const override { return nullptr; }
    private:
      MessageSource source_; MessageType type_; MessageLevel level_ = kMessageLevel_Log;
      String message_; uint32_t line_, column_; String source_id_;
    } value(source, type, message, line, column, source_id);
    auto* bridge = static_cast<ViewListenerBridge*>(data);
    bridge->state.Guard(false, [&] {
      bridge->listener->OnAddConsoleMessage(FromNativeView(view), value);
      return true;
    });
  }
};

class LoadListenerBridge {
public:
  LoadListenerBridge(CView* owner, LoadListener* listener) : owner(owner), listener(listener) {}
  CView* owner;
  LoadListener* listener;
  CallbackState state;
  static void Destroy(void* data) { delete static_cast<LoadListenerBridge*>(data); }
  using Callback = void (LoadListener::*)(View*, uint64_t, bool, const String&);
  static void Invoke(void* data, ULView view, uint64_t frame, bool main_frame,
                     ULString url, Callback callback) {
    auto* bridge = static_cast<LoadListenerBridge*>(data);
    bridge->state.Guard(false, [&] {
      (bridge->listener->*callback)(FromNativeView(view), frame, main_frame,
                                    FromBorrowedString(url));
      return true;
    });
  }
  static void Begin(void* d, ULView v, uint64_t f, bool m, ULString u) { Invoke(d,v,f,m,u,&LoadListener::OnBeginLoading); }
  static void Finish(void* d, ULView v, uint64_t f, bool m, ULString u) { Invoke(d,v,f,m,u,&LoadListener::OnFinishLoading); }
  static void Window(void* d, ULView v, uint64_t f, bool m, ULString u) { Invoke(d,v,f,m,u,&LoadListener::OnWindowObjectReady); }
  static void DOM(void* d, ULView v, uint64_t f, bool m, ULString u) { Invoke(d,v,f,m,u,&LoadListener::OnDOMReady); }
  static void Fail(void* data, ULView view, uint64_t frame, bool main_frame, ULString url,
                   ULString description, ULString domain, int code) {
    auto* bridge = static_cast<LoadListenerBridge*>(data);
    bridge->state.Guard(false, [&] {
      bridge->listener->OnFailLoading(
          FromNativeView(view), frame, main_frame, FromBorrowedString(url),
          FromBorrowedString(description), FromBorrowedString(domain), code);
      return true;
    });
  }
  static void History(void* data, ULView view) {
    auto* bridge = static_cast<LoadListenerBridge*>(data);
    bridge->state.Guard(false, [&] {
      bridge->listener->OnUpdateHistory(FromNativeView(view));
      return true;
    });
  }
};

} // namespace detail

class UL_CPP_EXPORT View {
public:
  virtual ~View() = default;
  virtual void AddRef() = 0;
  virtual void Release() = 0;
  virtual String url() = 0;
  virtual String title() = 0;
  virtual uint32_t width() const = 0;
  virtual uint32_t height() const = 0;
  virtual uint32_t display_id() const = 0;
  virtual void set_display_id(uint32_t id) = 0;
  virtual double device_scale() const = 0;
  virtual void set_device_scale(double scale) = 0;
  virtual bool is_accelerated() const = 0;
  virtual bool is_transparent() const = 0;
  virtual bool is_loading() = 0;
  virtual bool is_settled() = 0;
  virtual RenderTarget render_target() = 0;
  virtual Surface* surface() = 0;
  virtual void LoadHTML(const String& html, const String& url = "", bool add_to_history = false) = 0;
  virtual void LoadURL(const String& url) = 0;
  virtual void Resize(uint32_t width, uint32_t height) = 0;
  virtual void Resize(uint32_t width, uint32_t height, double device_scale) = 0;
  virtual RefPtr<JSContext> LockJSContext(const String& frame = "") = 0;
  virtual void* JavaScriptVM(const String& frame = "") = 0;
  virtual String EvaluateScript(const String& script, String* exception = nullptr,
                                const String& frame = "") = 0;
  virtual ULJSContext GetJSContext() = 0;
  virtual bool CanGoBack() = 0;
  virtual bool CanGoForward() = 0;
  virtual void GoBack() = 0;
  virtual void GoForward() = 0;
  virtual void GoToHistoryOffset(int offset) = 0;
  virtual void Reload() = 0;
  virtual void Stop() = 0;
  virtual void Focus() = 0;
  virtual void Unfocus() = 0;
  virtual bool HasFocus() = 0;
  virtual bool HasInputFocus() = 0;
  virtual Editor* editor() = 0;
  virtual void FireKeyEvent(const KeyEvent& evt) = 0;
  virtual void FireMouseEvent(const MouseEvent& evt) = 0;
  virtual void FireScrollEvent(const ScrollEvent& evt) = 0;
  virtual void set_view_listener(ViewListener* listener) = 0;
  virtual ViewListener* view_listener() const = 0;
  virtual void set_load_listener(LoadListener* listener) = 0;
  virtual LoadListener* load_listener() const = 0;
  virtual void set_download_listener(DownloadListener* listener) = 0;
  virtual DownloadListener* download_listener() const = 0;
  virtual void CancelDownload(DownloadId id) = 0;
  virtual void set_editor_listener(EditorListener* listener) = 0;
  virtual EditorListener* editor_listener() const = 0;
  virtual void set_network_listener(NetworkListener* listener) = 0;
  virtual NetworkListener* network_listener() const = 0;
  virtual void set_needs_paint(bool needs_paint) = 0;
  virtual bool needs_paint() const = 0;
  virtual void CreateLocalInspectorView() = 0;
  virtual void set_compositor_debug_info_enabled(bool enable) = 0;
  virtual bool compositor_debug_info_enabled() const = 0;
  virtual void set_visible(bool visible) = 0;
  virtual bool is_visible() const = 0;
  virtual void set_max_render_fps(uint32_t fps) = 0;
  virtual uint32_t max_render_fps() const = 0;
  virtual void set_preferred_color_scheme(ColorScheme scheme) = 0;
  virtual ColorScheme preferred_color_scheme() const = 0;
  virtual String RenderTreeAsString(uint32_t flags = 0) = 0;
  virtual String PageSource() = 0;
  virtual String DumpAsText(bool dump_child_frames = true) = 0;
  virtual uint32_t damage_verify_mismatches() const = 0;
  virtual IntRect damage_verify_last_bounds() const = 0;
  virtual RenderTarget damage_verify_render_target() const = 0;

  ULView native_handle() const { return handle_; }
protected:
  explicit View(ULView handle) : handle_(handle) {}
  ULView handle_;
};

namespace detail {

// These callbacks call a View member and therefore require its complete type.
inline ULView ViewListenerBridge::CreateChild(
    void* data, ULView view, ULString opener, ULString target, bool popup, ULIntRect rect) {
  auto* bridge = static_cast<ViewListenerBridge*>(data);
  return bridge->state.Guard<ULView>(nullptr, [&] {
    auto result = bridge->listener->OnCreateChildView(
        FromNativeView(view), FromBorrowedString(opener), FromBorrowedString(target),
        popup, FromC(rect));
    ULView handle = result ? result->native_handle() : nullptr;
    if (handle) bridge->retained_children.push_back(std::move(result));
    return handle;
  });
}

inline ULView ViewListenerBridge::CreateInspector(
    void* data, ULView view, bool local, ULString url) {
  auto* bridge = static_cast<ViewListenerBridge*>(data);
  return bridge->state.Guard<ULView>(nullptr, [&] {
    auto result = bridge->listener->OnCreateInspectorView(
        FromNativeView(view), local, FromBorrowedString(url));
    ULView handle = result ? result->native_handle() : nullptr;
    if (handle) bridge->retained_children.push_back(std::move(result));
    return handle;
  });
}

class JSContextLock final : public ::JSContext {
public:
  JSContextLock(ULView view, String frame, void* context)
      : view_(view), frame_(std::move(frame)), context_(context) {}
  ~JSContextLock() override {
    if (frame_.empty()) ulViewUnlockJSContext(view_);
    else {
      ULString value = MakeString(frame_);
      ulViewUnlockJSContextWithFrame(view_, value);
      ulDestroyString(value);
    }
  }
  void AddRef() override { ++references_; }
  void Release() override { if (--references_ == 0) delete this; }
  void* native_handle() const { return context_; }
private:
  ULView view_;
  String frame_;
  void* context_;
  unsigned references_ = 0;
};

class CView final : public ultralight::View {
public:
  explicit CView(ULView handle) : ultralight::View(handle) { RegisterNativeView(handle, this); }
  ~CView() override {
    UnregisterNativeView(handle_);
    ulViewSetChangeTitleCallback(handle_, nullptr, nullptr, nullptr);
    ulViewSetBeginLoadingCallback(handle_, nullptr, nullptr, nullptr);
    ulDestroyView(handle_);
  }
  void AddRef() override { references_.fetch_add(1, std::memory_order_relaxed); }
  void Release() override {
    if (references_.fetch_sub(1, std::memory_order_acq_rel) == 1)
      delete this;
  }
  String url() override { return FromBorrowedString(ulViewGetURL(handle_)); }
  String title() override { return FromBorrowedString(ulViewGetTitle(handle_)); }
  uint32_t width() const override { return ulViewGetWidth(handle_); }
  uint32_t height() const override { return ulViewGetHeight(handle_); }
  uint32_t display_id() const override { return ulViewGetDisplayId(handle_); }
  void set_display_id(uint32_t id) override { ulViewSetDisplayId(handle_, id); }
  double device_scale() const override { return ulViewGetDeviceScale(handle_); }
  void set_device_scale(double scale) override { ulViewSetDeviceScale(handle_, scale); }
  bool is_accelerated() const override { return ulViewIsAccelerated(handle_); }
  bool is_transparent() const override { return ulViewIsTransparent(handle_); }
  bool is_loading() override { return ulViewIsLoading(handle_); }
  bool is_settled() override { return ulViewIsSettled(handle_); }
  RenderTarget render_target() override { return RenderTarget(ulViewGetRenderTarget(handle_)); }
  Surface* surface() override {
    auto value = ulViewGetSurface(handle_);
    if (!value) return nullptr;
    if (!surface_ || surface_->native_handle() != value)
      surface_ = std::make_unique<BitmapSurface>(value, true);
    return surface_.get();
  }
  void LoadHTML(const String& html, const String& url, bool history) override {
    ULString h = MakeString(html), u = MakeString(url);
    ulViewLoadHTMLWithParams(handle_, h, u, history);
    ulDestroyString(h); ulDestroyString(u);
    RethrowCallbackException();
  }
  void LoadURL(const String& url) override {
    ULString value = MakeString(url); ulViewLoadURL(handle_, value); ulDestroyString(value);
    RethrowCallbackException();
  }
  void Resize(uint32_t w, uint32_t h) override { ulViewResize(handle_, w, h); }
  void Resize(uint32_t w, uint32_t h, double scale) override { ulViewResizeWithScale(handle_,w,h,scale); }
  RefPtr<JSContext> LockJSContext(const String& frame) override {
    // The C ABI's lock currently returns an opaque context pointer.
    ULString f = MakeString(frame);
    void* context = ulViewLockJSContextWithFrame(handle_, f);
    ulDestroyString(f);
    return context ? RefPtr<JSContext>(new JSContextLock(handle_, frame, context)) : nullptr;
  }
  void* JavaScriptVM(const String& frame) override {
    ULString f = MakeString(frame); void* result = ulViewJavaScriptVMWithFrame(handle_, f);
    ulDestroyString(f); return result;
  }
  String EvaluateScript(const String& script, String* exception, const String& frame) override {
    ULString s = MakeString(script), f = MakeString(frame), error = nullptr;
    ULString result = ulViewEvaluateScriptWithFrame(handle_, s, &error, f);
    if (exception) *exception = FromBorrowedString(error);
    String value = FromBorrowedString(result);
    ulDestroyString(s); ulDestroyString(f); return value;
  }
  ULJSContext GetJSContext() override { return ulViewGetJSContext(handle_); }
  bool CanGoBack() override { return ulViewCanGoBack(handle_); }
  bool CanGoForward() override { return ulViewCanGoForward(handle_); }
  void GoBack() override { ulViewGoBack(handle_); }
  void GoForward() override { ulViewGoForward(handle_); }
  void GoToHistoryOffset(int offset) override { ulViewGoToHistoryOffset(handle_, offset); }
  void Reload() override { ulViewReload(handle_); }
  void Stop() override { ulViewStop(handle_); }
  void Focus() override { ulViewFocus(handle_); }
  void Unfocus() override { ulViewUnfocus(handle_); }
  bool HasFocus() override { return ulViewHasFocus(handle_); }
  bool HasInputFocus() override { return ulViewHasInputFocus(handle_); }
  Editor* editor() override { return nullptr; }
  void FireKeyEvent(const KeyEvent& e) override {
    ULString text = MakeString(e.text), unmodified = MakeString(e.unmodified_text);
    ULKeyEvent event = ulCreateKeyEvent(e.type, e.modifiers, e.virtual_key_code,
      e.native_key_code, text, unmodified, e.is_keypad, e.is_auto_repeat, e.is_system_key);
    ulViewFireKeyEvent(handle_, event); ulDestroyKeyEvent(event);
    ulDestroyString(text); ulDestroyString(unmodified);
  }
  void FireMouseEvent(const MouseEvent& e) override {
    ULMouseEvent event = ulCreateMouseEvent(e.type,e.x,e.y,e.button);
    ulViewFireMouseEvent(handle_,event); ulDestroyMouseEvent(event);
  }
  void FireScrollEvent(const ScrollEvent& e) override {
    ULScrollEvent event = ulCreateScrollEvent(e.type,e.delta_x,e.delta_y,0,0);
    ulViewFireScrollEvent(handle_,event); ulDestroyScrollEvent(event);
  }
  void set_view_listener(ViewListener* listener) override {
    view_listener_ = listener;
    view_bridge_ = listener ? new ViewListenerBridge(this, listener) : nullptr;
    auto* b = view_bridge_;
    ulViewSetChangeTitleCallback(handle_, listener ? ViewListenerBridge::Title : nullptr,b,listener ? ViewListenerBridge::Destroy : nullptr);
    // The first registration owns the bridge. All other registrations borrow
    // it; replacing or clearing that registration destroys it exactly once.
    ulViewSetChangeURLCallback(handle_, listener ? ViewListenerBridge::URL : nullptr,b,nullptr);
    ulViewSetChangeTooltipCallback(handle_, listener ? ViewListenerBridge::Tooltip : nullptr,b,nullptr);
    ulViewSetChangeCursorCallback(handle_, listener ? ViewListenerBridge::Cursor : nullptr,b,nullptr);
    ulViewSetAddConsoleMessageCallback(handle_, listener ? ViewListenerBridge::Console : nullptr,b,nullptr);
    ulViewSetCreateChildViewCallback(handle_, listener ? ViewListenerBridge::CreateChild : nullptr,b,nullptr);
    ulViewSetCreateInspectorViewCallback(handle_, listener ? ViewListenerBridge::CreateInspector : nullptr,b,nullptr);
    ulViewSetRequestCloseCallback(handle_, listener ? ViewListenerBridge::Close : nullptr,b,nullptr);
  }
  ViewListener* view_listener() const override { return view_listener_; }
  void set_load_listener(LoadListener* listener) override {
    load_listener_ = listener;
    load_bridge_ = listener ? new LoadListenerBridge(this, listener) : nullptr;
    auto* b = load_bridge_;
    ulViewSetBeginLoadingCallback(handle_, listener ? LoadListenerBridge::Begin : nullptr,b,listener ? LoadListenerBridge::Destroy : nullptr);
    ulViewSetFinishLoadingCallback(handle_, listener ? LoadListenerBridge::Finish : nullptr,b,nullptr);
    ulViewSetFailLoadingCallback(handle_, listener ? LoadListenerBridge::Fail : nullptr,b,nullptr);
    ulViewSetWindowObjectReadyCallback(handle_, listener ? LoadListenerBridge::Window : nullptr,b,nullptr);
    ulViewSetDOMReadyCallback(handle_, listener ? LoadListenerBridge::DOM : nullptr,b,nullptr);
    ulViewSetUpdateHistoryCallback(handle_, listener ? LoadListenerBridge::History : nullptr,b,nullptr);
  }
  LoadListener* load_listener() const override { return load_listener_; }
  void set_download_listener(DownloadListener* listener) override { download_listener_ = listener; }
  DownloadListener* download_listener() const override { return download_listener_; }
  void CancelDownload(DownloadId id) override { ulViewCancelDownload(handle_, id); }
  void set_editor_listener(EditorListener* listener) override { editor_listener_ = listener; }
  EditorListener* editor_listener() const override { return editor_listener_; }
  void set_network_listener(NetworkListener* listener) override { network_listener_ = listener; }
  NetworkListener* network_listener() const override { return network_listener_; }
  void set_needs_paint(bool value) override { ulViewSetNeedsPaint(handle_, value); }
  bool needs_paint() const override { return ulViewGetNeedsPaint(handle_); }
  void CreateLocalInspectorView() override { ulViewCreateLocalInspectorView(handle_); }
  void set_compositor_debug_info_enabled(bool value) override { ulViewSetCompositorDebugInfoEnabled(handle_,value); }
  bool compositor_debug_info_enabled() const override { return ulViewGetCompositorDebugInfoEnabled(handle_); }
  void set_visible(bool value) override { ulViewSetVisible(handle_,value); }
  bool is_visible() const override { return ulViewIsVisible(handle_); }
  void set_max_render_fps(uint32_t value) override { ulViewSetMaxRenderFps(handle_,value); }
  uint32_t max_render_fps() const override { return ulViewGetMaxRenderFps(handle_); }
  void set_preferred_color_scheme(ColorScheme value) override { ulViewSetPreferredColorScheme(handle_,static_cast<int>(value)); }
  ColorScheme preferred_color_scheme() const override { return static_cast<ColorScheme>(ulViewGetPreferredColorScheme(handle_)); }
  String RenderTreeAsString(uint32_t = 0) override { return String(); }
  String PageSource() override { return String(); }
  String DumpAsText(bool = true) override { return String(); }
  uint32_t damage_verify_mismatches() const override { return 0; }
  IntRect damage_verify_last_bounds() const override { return IntRect(); }
  RenderTarget damage_verify_render_target() const override { return RenderTarget(); }

private:
  void RethrowCallbackException() {
    if (view_bridge_) view_bridge_->state.Rethrow();
    if (load_bridge_) load_bridge_->state.Rethrow();
  }

  std::atomic<unsigned> references_{0};
  std::unique_ptr<BitmapSurface> surface_;
  // Borrowed back from the C registrations; their Destroy callbacks own them.
  ViewListenerBridge* view_bridge_ = nullptr;
  LoadListenerBridge* load_bridge_ = nullptr;
  ViewListener* view_listener_ = nullptr;
  LoadListener* load_listener_ = nullptr;
  DownloadListener* download_listener_ = nullptr;
  EditorListener* editor_listener_ = nullptr;
  NetworkListener* network_listener_ = nullptr;
};

} // namespace detail
} // namespace ultralight

#ifndef ULTRALIGHT_NO_NATIVE_VIEW_REGISTRY
#include <mutex>
#include <unordered_map>
namespace ultralight { namespace detail {
inline std::mutex& NativeViewRegistryMutex() { static std::mutex value; return value; }
inline std::unordered_map<ULView, View*>& NativeViewRegistry() {
  static std::unordered_map<ULView, View*> value; return value;
}
inline View* FromNativeView(ULView view) {
  std::lock_guard<std::mutex> lock(NativeViewRegistryMutex());
  auto it = NativeViewRegistry().find(view);
  return it == NativeViewRegistry().end() ? nullptr : it->second;
}
inline void RegisterNativeView(ULView handle, View* view) {
  std::lock_guard<std::mutex> lock(NativeViewRegistryMutex());
  NativeViewRegistry()[handle] = view;
}
inline void UnregisterNativeView(ULView handle) {
  std::lock_guard<std::mutex> lock(NativeViewRegistryMutex());
  NativeViewRegistry().erase(handle);
}
}} // namespace ultralight::detail

namespace ultralight { namespace detail {
inline void RefPtrAddRef(View* ptr) { ptr->AddRef(); }
inline void RefPtrRelease(View* ptr) { ptr->Release(); }
}} // namespace ultralight::detail
#endif
