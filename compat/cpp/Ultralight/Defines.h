#ifndef ULTRALIGHT_DEFINES_H
#define ULTRALIGHT_DEFINES_H

#include <cstddef>
#include <cstdint>

// This compatibility layer is header-only. C++ classes must not carry
// dllimport because their inline methods and vtables are emitted locally.
#define UL_CPP_EXPORT
// Official auxiliary headers also use this spelling for non-class interfaces.
#ifndef UExport
#  define UExport
#endif

// Keep this expansion identical to the existing C ABI's default definition;
// CAPI_Types.h intentionally defines the macro unconditionally.
#ifndef ULExport
#  if defined(_WIN32)
#    define ULExport __declspec(dllimport)
#  else
#    define ULExport __attribute__((visibility("default")))
#  endif
#endif

#ifndef ULPivate
#  if defined(_WIN32)
#    define ULPivate
#  else
#    define ULPivate __attribute__((visibility("hidden")))
#  endif
#endif

#if defined(__GNUC__) || defined(__clang__)
#  define UL_DEPRECATED(message) __attribute__((deprecated(message)))
#elif defined(_MSC_VER)
#  define UL_DEPRECATED(message) __declspec(deprecated(message))
#else
#  define UL_DEPRECATED(message)
#endif

#define ULTRALIGHT_VERSION_MAJOR 2
#define ULTRALIGHT_VERSION_MINOR 0
#define ULTRALIGHT_VERSION_PATCH 0

#endif // ULTRALIGHT_DEFINES_H
