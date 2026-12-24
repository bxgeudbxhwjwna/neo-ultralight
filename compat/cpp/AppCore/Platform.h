#pragma once

namespace ultralight {
class FontLoader;

// No native AppCore font loader is shipped with the header-only compatibility
// layer. Returning null selects Ultralight's built-in default font loader.
inline FontLoader* GetPlatformFontLoader() { return nullptr; }
} // namespace ultralight
