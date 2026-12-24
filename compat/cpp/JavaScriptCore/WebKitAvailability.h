#ifndef WebKitAvailability_h
#define WebKitAvailability_h

// Availability annotations are irrelevant to the desktop C ABI shim.
#ifndef JSC_API_AVAILABLE
#define JSC_API_AVAILABLE(...)
#endif
#ifndef JSC_API_DEPRECATED
#define JSC_API_DEPRECATED(...)
#endif

#endif
