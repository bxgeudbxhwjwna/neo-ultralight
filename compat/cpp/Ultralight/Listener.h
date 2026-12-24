#ifndef ULTRALIGHT_LISTENER_H
#define ULTRALIGHT_LISTENER_H

#include "ConsoleMessage.h"
#include "Geometry.h"
#include "RefPtr.h"
#include "String.h"

#include <cstdint>

namespace ultralight {

class View;

enum Cursor {
  kCursor_Pointer = 0,
  kCursor_Cross,
  kCursor_Hand,
  kCursor_IBeam,
  kCursor_Wait,
  kCursor_Help,
  kCursor_EastResize,
  kCursor_NorthResize,
  kCursor_NorthEastResize,
  kCursor_NorthWestResize,
  kCursor_SouthResize,
  kCursor_SouthEastResize,
  kCursor_SouthWestResize,
  kCursor_WestResize,
  kCursor_NorthSouthResize,
  kCursor_EastWestResize,
  kCursor_NorthEastSouthWestResize,
  kCursor_NorthWestSouthEastResize,
  kCursor_ColumnResize,
  kCursor_RowResize,
  kCursor_MiddlePanning,
  kCursor_EastPanning,
  kCursor_NorthPanning,
  kCursor_NorthEastPanning,
  kCursor_NorthWestPanning,
  kCursor_SouthPanning,
  kCursor_SouthEastPanning,
  kCursor_SouthWestPanning,
  kCursor_WestPanning,
  kCursor_Move,
  kCursor_VerticalText,
  kCursor_Cell,
  kCursor_ContextMenu,
  kCursor_Alias,
  kCursor_Progress,
  kCursor_NoDrop,
  kCursor_Copy,
  kCursor_None,
  kCursor_NotAllowed,
  kCursor_ZoomIn,
  kCursor_ZoomOut,
  kCursor_Grab,
  kCursor_Grabbing,
  kCursor_Custom
};

class UL_CPP_EXPORT LoadListener {
public:
  virtual ~LoadListener() = default;
  virtual void OnBeginLoading(View* caller, uint64_t frame_id, bool is_main_frame,
                              const String& url);
  virtual void OnFinishLoading(View* caller, uint64_t frame_id, bool is_main_frame,
                               const String& url);
  virtual void OnFailLoading(View* caller, uint64_t frame_id, bool is_main_frame,
                             const String& url, const String& description,
                             const String& error_domain, int error_code);
  virtual void OnWindowObjectReady(View* caller, uint64_t frame_id, bool is_main_frame,
                                   const String& url);
  virtual void OnDOMReady(View* caller, uint64_t frame_id, bool is_main_frame,
                          const String& url);
  virtual void OnUpdateHistory(View* caller);
};

class UL_CPP_EXPORT ViewListener {
public:
  virtual ~ViewListener() = default;
  virtual void OnChangeTitle(View* caller, const String& title);
  virtual void OnChangeURL(View* caller, const String& url);
  virtual void OnChangeTooltip(View* caller, const String& tooltip);
  virtual void OnChangeCursor(View* caller, Cursor cursor);
  virtual void OnAddConsoleMessage(View* caller, const ConsoleMessage& console_message);
  virtual RefPtr<View> OnCreateChildView(View* caller, const String& opener_url,
                                         const String& target_url, bool is_popup,
                                         const IntRect& popup_rect);
  virtual RefPtr<View> OnCreateInspectorView(View* caller, bool is_local,
                                             const String& inspected_url);
  virtual void OnRequestClose(View* caller);
};

inline void LoadListener::OnBeginLoading(View*, uint64_t, bool, const String&) {}
inline void LoadListener::OnFinishLoading(View*, uint64_t, bool, const String&) {}
inline void LoadListener::OnFailLoading(View*, uint64_t, bool, const String&, const String&,
                                       const String&, int) {}
inline void LoadListener::OnWindowObjectReady(View*, uint64_t, bool, const String&) {}
inline void LoadListener::OnDOMReady(View*, uint64_t, bool, const String&) {}
inline void LoadListener::OnUpdateHistory(View*) {}
inline void ViewListener::OnChangeTitle(View*, const String&) {}
inline void ViewListener::OnChangeURL(View*, const String&) {}
inline void ViewListener::OnChangeTooltip(View*, const String&) {}
inline void ViewListener::OnChangeCursor(View*, Cursor) {}
inline void ViewListener::OnAddConsoleMessage(View*, const ConsoleMessage&) {}
inline RefPtr<View> ViewListener::OnCreateChildView(View*, const String&, const String&, bool,
                                                   const IntRect&) {
  return nullptr;
}
inline RefPtr<View> ViewListener::OnCreateInspectorView(View*, bool, const String&) {
  return nullptr;
}
inline void ViewListener::OnRequestClose(View*) {}

} // namespace ultralight

#endif // ULTRALIGHT_LISTENER_H
