#ifndef ULTRALIGHT_KEYEVENT_H
#define ULTRALIGHT_KEYEVENT_H

#include "KeyCodes.h"
#include "String.h"

#include <cstdint>

namespace ultralight {

struct UL_CPP_EXPORT KeyEvent {
  enum Type {
    kType_KeyDown,
    kType_KeyUp,
    kType_RawKeyDown,
    kType_Char
  };

  enum Modifiers {
    kMod_AltKey = 1 << 0,
    kMod_CtrlKey = 1 << 1,
    kMod_MetaKey = 1 << 2,
    kMod_ShiftKey = 1 << 3
  };

  Type type = kType_KeyDown;
  unsigned modifiers = 0;
  int virtual_key_code = 0;
  int native_key_code = 0;
  String text;
  String unmodified_text;
  String key_identifier;
  bool is_keypad = false;
  bool is_auto_repeat = false;
  bool is_system_key = false;
};

namespace detail {

inline void AssignKeyIdentifier(int code, String& result) {
  using namespace KeyCodes;
  const char16_t* identifier = nullptr;
  switch (code) {
    case GK_BACK: identifier = u"U+0008"; break;
    case GK_TAB: identifier = u"U+0009"; break;
    case GK_CLEAR: identifier = u"Clear"; break;
    case GK_RETURN: identifier = u"Enter"; break;
    case GK_SHIFT: case GK_LSHIFT: case GK_RSHIFT: identifier = u"Shift"; break;
    case GK_CONTROL: case GK_LCONTROL: case GK_RCONTROL: identifier = u"Control"; break;
    case GK_MENU: case GK_LMENU: case GK_RMENU: identifier = u"Alt"; break;
    case GK_PAUSE: identifier = u"Pause"; break;
    case GK_CAPITAL: identifier = u"CapsLock"; break;
    case GK_KANA: identifier = u"KanaMode"; break;
    case GK_HANJA: identifier = u"KanjiMode"; break;
    case GK_ESCAPE: identifier = u"U+001B"; break;
    case GK_CONVERT: identifier = u"Convert"; break;
    case GK_NONCONVERT: identifier = u"NonConvert"; break;
    case GK_SPACE: identifier = u"U+0020"; break;
    case GK_PRIOR: identifier = u"PageUp"; break;
    case GK_NEXT: identifier = u"PageDown"; break;
    case GK_END: identifier = u"End"; break;
    case GK_HOME: identifier = u"Home"; break;
    case GK_LEFT: identifier = u"Left"; break;
    case GK_UP: identifier = u"Up"; break;
    case GK_RIGHT: identifier = u"Right"; break;
    case GK_DOWN: identifier = u"Down"; break;
    case GK_SELECT: identifier = u"Select"; break;
    case GK_PRINT: identifier = u"Print"; break;
    case GK_EXECUTE: identifier = u"Execute"; break;
    case GK_SNAPSHOT: identifier = u"PrintScreen"; break;
    case GK_INSERT: identifier = u"Insert"; break;
    case GK_DELETE: identifier = u"U+007F"; break;
    case GK_HELP: identifier = u"Help"; break;
    case GK_LWIN: case GK_RWIN: identifier = u"Meta"; break;
    case GK_APPS: identifier = u"Apps"; break;
    case GK_SLEEP: identifier = u"Standby"; break;
    case GK_NUMLOCK: identifier = u"NumLock"; break;
    case GK_SCROLL: identifier = u"Scroll"; break;
    case GK_VOLUME_MUTE: identifier = u"VolumeMute"; break;
    case GK_VOLUME_DOWN: identifier = u"VolumeDown"; break;
    case GK_VOLUME_UP: identifier = u"VolumeUp"; break;
    case GK_MEDIA_NEXT_TRACK: identifier = u"MediaNextTrack"; break;
    case GK_MEDIA_PREV_TRACK: identifier = u"MediaPreviousTrack"; break;
    case GK_MEDIA_STOP: identifier = u"MediaStop"; break;
    case GK_MEDIA_PLAY_PAUSE: identifier = u"MediaPlayPause"; break;
    default: break;
  }

  if (identifier) {
    result = identifier;
  } else if (code >= GK_F1 && code <= GK_F24) {
    result = String16(u"F") + String16(std::to_string(code - GK_F1 + 1).c_str());
  } else if (code >= GK_A && code <= GK_Z) {
    result = String16(static_cast<size_t>(1), static_cast<char16_t>(code));
  } else {
    result.clear();
  }
}

inline char16_t PrintableKeyCharacter(int code, bool shift) {
  using namespace KeyCodes;
  if (code >= GK_A && code <= GK_Z)
    return static_cast<char16_t>(shift ? code : code + ('a' - 'A'));
  if (code >= GK_0 && code <= GK_9) {
    if (!shift)
      return static_cast<char16_t>(code);
    constexpr char16_t shifted[] = {u')', u'!', u'@', u'#', u'$', u'%', u'^', u'&', u'*', u'('};
    return shifted[code - GK_0];
  }
  if (code >= GK_NUMPAD0 && code <= GK_NUMPAD9)
    return static_cast<char16_t>(GK_0 + code - GK_NUMPAD0);
  switch (code) {
    case GK_SPACE: return u' ';
    case GK_RETURN: return u'\r';
    case GK_TAB: return u'\t';
    case GK_OEM_1: return shift ? u':' : u';';
    case GK_OEM_PLUS: return shift ? u'+' : u'=';
    case GK_OEM_COMMA: return shift ? u'<' : u',';
    case GK_OEM_MINUS: return shift ? u'_' : u'-';
    case GK_OEM_PERIOD: return shift ? u'>' : u'.';
    case GK_OEM_2: return shift ? u'?' : u'/';
    case GK_OEM_3: return shift ? u'~' : u'`';
    case GK_OEM_4: return shift ? u'{' : u'[';
    case GK_OEM_5: return shift ? u'|' : u'\\';
    case GK_OEM_6: return shift ? u'}' : u']';
    case GK_OEM_7: return shift ? u'"' : u'\'';
    case GK_MULTIPLY: return u'*';
    case GK_ADD: return u'+';
    case GK_SUBTRACT: return u'-';
    case GK_DECIMAL: return u'.';
    case GK_DIVIDE: return u'/';
    default: return 0;
  }
}

} // namespace detail

inline void UL_CPP_EXPORT GetKeyIdentifierFromVirtualKeyCode(int virtual_key_code, String& result) {
  detail::AssignKeyIdentifier(virtual_key_code, result);
}

inline void UL_CPP_EXPORT GetKeyFromVirtualKeyCode(int virtual_key_code, bool shift, String& result) {
  const char16_t ch = detail::PrintableKeyCharacter(virtual_key_code, shift);
  if (ch)
    result = String16(static_cast<size_t>(1), ch);
  else
    result.clear();
}

} // namespace ultralight

#endif // ULTRALIGHT_KEYEVENT_H
