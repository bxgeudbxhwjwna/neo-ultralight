#pragma once

#include <Ultralight/Defines.h>
#include <Ultralight/RefPtr.h>
#include <Ultralight/Session.h>
#include <Ultralight/View.h>
#include <Ultralight/GamepadEvent.h>
#include <Ultralight/platform/Platform.h>

#include <atomic>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <mutex>
#include <stdexcept>
#include <type_traits>
#include <utility>
#include <vector>

namespace ultralight {

namespace detail {
template<typename Fn> void InvokeTaskCallable(void* user_data) { (*static_cast<Fn*>(user_data))(); }
template<typename Fn> void DeleteTaskCallable(void* user_data) { delete static_cast<Fn*>(user_data); }
}

enum class RecycleMode : uint8_t { Lightweight, Full };

class UL_CPP_EXPORT Renderer {
public:
  static RefPtr<Renderer> Create();

  virtual ~Renderer() = default;
  virtual void AddRef() = 0;
  virtual void Release() = 0;
  virtual RefPtr<Session> CreateSession(bool is_persistent, const String& name) = 0;
  virtual RefPtr<Session> default_session() = 0;
  virtual RefPtr<View> CreateView(uint32_t width, uint32_t height, const ViewConfig& config,
                                  RefPtr<Session> session) = 0;
  virtual void Update() = 0;
  virtual void RefreshDisplay(uint32_t display_id) = 0;
  virtual void RefreshDisplay(uint32_t display_id, double target_timestamp) = 0;
  virtual void PostTask(void (*task)(void*), void* user_data,
                        void (*destroy_user_data)(void*) = nullptr) = 0;
  virtual void PostDelayedTask(double delay_ms, void (*task)(void*), void* user_data,
                               void (*destroy_user_data)(void*) = nullptr) = 0;
  template<typename F, typename = std::enable_if_t<std::is_invocable_v<std::decay_t<F>&>>>
  void PostTask(F&& callback) {
    using Fn = std::decay_t<F>;
    auto* fn = new Fn(std::forward<F>(callback));
    PostTask(&detail::InvokeTaskCallable<Fn>, fn, &detail::DeleteTaskCallable<Fn>);
  }
  template<typename F, typename = std::enable_if_t<std::is_invocable_v<std::decay_t<F>&>>>
  void PostDelayedTask(double delay_ms, F&& callback) {
    using Fn = std::decay_t<F>;
    auto* fn = new Fn(std::forward<F>(callback));
    PostDelayedTask(delay_ms, &detail::InvokeTaskCallable<Fn>, fn, &detail::DeleteTaskCallable<Fn>);
  }
  virtual void Render() = 0;
  [[deprecated("Use Render() instead.")]]
  virtual void RenderOnly(View** view_array, size_t view_array_len) = 0;
  virtual void Recycle(RecycleMode mode = RecycleMode::Lightweight) = 0;
  virtual void PurgeMemory() = 0;
  virtual void LogMemoryUsage() = 0;
  virtual String GetMemoryUsage() = 0;
  virtual void set_system_color_scheme(ColorScheme scheme) = 0;
  virtual ColorScheme system_color_scheme() const = 0;
  virtual bool StartRemoteInspectorServer(const char* address, uint16_t port) = 0;
  virtual void SetGamepadDetails(uint32_t index, const String& id, uint32_t axis_count,
                                 uint32_t button_count) = 0;
  virtual void FireGamepadEvent(const GamepadEvent& evt) = 0;
  virtual void FireGamepadAxisEvent(const GamepadAxisEvent& evt) = 0;
  virtual void FireGamepadButtonEvent(const GamepadButtonEvent& evt) = 0;
#if UL_HAS(RENDER_TRACE)
  virtual bool BeginRenderTrace(const char* output_path, bool verbose = true) = 0;
  virtual void EndRenderTrace() = 0;
  virtual bool is_render_trace_active() const = 0;
#endif
  virtual void SetDisplayRefreshRate(uint32_t display_id, double refresh_rate) = 0;
  virtual double display_refresh_rate(uint32_t display_id) const = 0;
  virtual void SetDisplayUsesCustomClock(uint32_t display_id, bool uses_custom_clock) = 0;
  virtual bool display_uses_custom_clock(uint32_t display_id) const = 0;

  ULRenderer native_handle() const { return handle_; }
protected:
  explicit Renderer(ULRenderer handle) : handle_(handle) {}
  ULRenderer handle_;
};

namespace detail {

extern "C" {
ULExport ULRenderer ulCreateRenderer(ULConfig);
ULExport void ulDestroyRenderer(ULRenderer);
ULExport void ulUpdate(ULRenderer);
ULExport void ulRefreshDisplay(ULRenderer, uint32_t);
ULExport void ulRefreshDisplayWithTimestamp(ULRenderer, uint32_t, double);
ULExport void ulRendererPostTask(ULRenderer, void (*)(void*), void*, ULUserDataDestroyCallback);
ULExport void ulRendererPostDelayedTask(ULRenderer, double, void (*)(void*), void*, ULUserDataDestroyCallback);
ULExport void ulRender(ULRenderer);
ULExport void ulRenderOnly(ULRenderer, ULView*, uint32_t);
ULExport void ulRecycle(ULRenderer, int);
ULExport void ulPurgeMemory(ULRenderer);
ULExport void ulLogMemoryUsage(ULRenderer);
ULExport ULString ulGetMemoryUsage(ULRenderer);
ULExport void ulRendererSetSystemColorScheme(ULRenderer, int);
ULExport int ulRendererGetSystemColorScheme(ULRenderer);
ULExport bool ulStartRemoteInspectorServer(ULRenderer, const char*, uint16_t);
ULExport ULSession ulCreateSession(ULRenderer, bool, ULString);
ULExport ULSession ulDefaultSession(ULRenderer);
ULExport ULView ulCreateView(ULRenderer, uint32_t, uint32_t, ULViewConfig, ULSession);
ULExport void ulRendererSetDisplayRefreshRate(ULRenderer, uint32_t, double);
ULExport double ulRendererGetDisplayRefreshRate(ULRenderer, uint32_t);
ULExport void ulRendererSetDisplayUsesCustomClock(ULRenderer, uint32_t, bool);
ULExport bool ulRendererGetDisplayUsesCustomClock(ULRenderer, uint32_t);
}

class CRenderer final : public Renderer {
public:
  explicit CRenderer(ULRenderer handle) : Renderer(handle) {}
  ~CRenderer() override { ulDestroyRenderer(handle_); }
  void AddRef() override { references_.fetch_add(1, std::memory_order_relaxed); }
  void Release() override {
    if (references_.fetch_sub(1, std::memory_order_acq_rel) == 1)
      delete this;
  }
  RefPtr<Session> CreateSession(bool persistent, const String& name) override {
    ULString n = MakeString(name);
    ULSession result = ulCreateSession(handle_, persistent, n);
    ulDestroyString(n);
    return result ? RefPtr<Session>(new CSession(result, true)) : nullptr;
  }
  RefPtr<Session> default_session() override {
    ULSession result = ulDefaultSession(handle_);
    return result ? RefPtr<Session>(new CSession(result, false)) : nullptr;
  }
  RefPtr<View> CreateView(uint32_t width, uint32_t height, const ViewConfig& config,
                          RefPtr<Session> session) override {
    CViewConfigHandle native;
    ApplyViewConfig(config, native.get());
    ULView result = ulCreateView(handle_, width, height, native.get(),
                                 session ? session->native_handle() : nullptr);
    return result ? RefPtr<View>(new CView(result)) : nullptr;
  }
  void Update() override { ulUpdate(handle_); }
  void RefreshDisplay(uint32_t id) override { ulRefreshDisplay(handle_, id); }
  void RefreshDisplay(uint32_t id, double timestamp) override {
    ulRefreshDisplayWithTimestamp(handle_, id, timestamp);
  }
  void PostTask(void (*task)(void*), void* data, void (*destroy)(void*)) override {
    ulRendererPostTask(handle_, task, data, destroy);
  }
  void PostDelayedTask(double delay, void (*task)(void*), void* data,
                       void (*destroy)(void*)) override {
    ulRendererPostDelayedTask(handle_, delay, task, data, destroy);
  }
  void Render() override { ulRender(handle_); }
  void RenderOnly(View** views, size_t count) override {
    if (count > UINT32_MAX) throw std::length_error("too many views to render");
    std::vector<ULView> native_views;
    native_views.reserve(count);
    for (size_t i = 0; i < count; ++i) {
      if (!views[i]) throw std::invalid_argument("cannot render a null view");
      native_views.push_back(views[i]->native_handle());
    }
    ulRenderOnly(handle_, native_views.data(), static_cast<uint32_t>(count));
  }
  void Recycle(RecycleMode mode) override { ulRecycle(handle_, static_cast<int>(mode)); }
  void PurgeMemory() override { ulPurgeMemory(handle_); }
  void LogMemoryUsage() override { ulLogMemoryUsage(handle_); }
  String GetMemoryUsage() override { return FromBorrowedString(ulGetMemoryUsage(handle_)); }
  void set_system_color_scheme(ColorScheme value) override {
    ulRendererSetSystemColorScheme(handle_, static_cast<int>(value));
  }
  ColorScheme system_color_scheme() const override {
    return static_cast<ColorScheme>(ulRendererGetSystemColorScheme(handle_));
  }
  bool StartRemoteInspectorServer(const char* address, uint16_t port) override {
    return ulStartRemoteInspectorServer(handle_, address, port);
  }
  void SetGamepadDetails(uint32_t, const String&, uint32_t, uint32_t) override {}
  void FireGamepadEvent(const GamepadEvent&) override {}
  void FireGamepadAxisEvent(const GamepadAxisEvent&) override {}
  void FireGamepadButtonEvent(const GamepadButtonEvent&) override {}
#if UL_HAS(RENDER_TRACE)
  bool BeginRenderTrace(const char*, bool) override { return false; }
  void EndRenderTrace() override {}
  bool is_render_trace_active() const override { return false; }
#endif
  void SetDisplayRefreshRate(uint32_t id, double rate) override {
    ulRendererSetDisplayRefreshRate(handle_, id, rate);
  }
  double display_refresh_rate(uint32_t id) const override {
    return ulRendererGetDisplayRefreshRate(handle_, id);
  }
  void SetDisplayUsesCustomClock(uint32_t id, bool value) override {
    ulRendererSetDisplayUsesCustomClock(handle_, id, value);
  }
  bool display_uses_custom_clock(uint32_t id) const override {
    return ulRendererGetDisplayUsesCustomClock(handle_, id);
  }
private:
  std::atomic<unsigned> references_{0};
};

} // namespace detail

inline RefPtr<Renderer> Renderer::Create() {
  auto handle = detail::ulCreateRenderer(Platform::instance().native_config());
  return handle ? RefPtr<Renderer>(new detail::CRenderer(handle)) : nullptr;
}

} // namespace ultralight
