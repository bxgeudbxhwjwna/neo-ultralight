#pragma once

// Umbrella header for the C++ compatibility surface. Missing optional SDK
// facilities are deliberately not pulled in from the official SDK.
#include <Ultralight/Defines.h>
#include <Ultralight/RefPtr.h>
#include <Ultralight/String8.h>
#include <Ultralight/String16.h>
#include <Ultralight/String32.h>
#include <Ultralight/String.h>
#include <Ultralight/Bitmap.h>
#include <Ultralight/BitmapSurface.h>
#include <Ultralight/Buffer.h>
#include <Ultralight/ClipboardData.h>
#include <Ultralight/Config.h>
#include <Ultralight/ConsoleMessage.h>
#include <Ultralight/View.h>
#include <Ultralight/Session.h>
#include <Ultralight/KeyCodes.h>
#include <Ultralight/KeyEvent.h>
#include <Ultralight/Listener.h>
#include <Ultralight/Matrix.h>
#include <Ultralight/MouseEvent.h>
#include <Ultralight/Renderer.h>
#include <Ultralight/Geometry.h>
#include <Ultralight/RenderTarget.h>
#include <Ultralight/ScrollEvent.h>
#include <Ultralight/GamepadEvent.h>
#include <Ultralight/platform/Platform.h>
#include <Ultralight/platform/Config.h>
#include <Ultralight/platform/GPUDriver.h>
#include <Ultralight/platform/FileSystem.h>
#include <Ultralight/platform/Surface.h>
#include <Ultralight/platform/Clipboard.h>
#include <Ultralight/platform/Logger.h>
