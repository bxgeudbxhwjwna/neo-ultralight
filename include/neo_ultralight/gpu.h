#ifndef NEO_ULTRALIGHT_GPU_H
#define NEO_ULTRALIGHT_GPU_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32) && defined(NEO_ULTRALIGHT_BUILD)
#define NEO_ULTRALIGHT_EXPORT __declspec(dllexport)
#elif defined(_WIN32)
#define NEO_ULTRALIGHT_EXPORT __declspec(dllimport)
#else
#define NEO_ULTRALIGHT_EXPORT
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* Optional Direct3D 12 BGRA8 transfer API; build Rust with --features gpu. */
typedef struct GpuContext NeoGpuContext;
typedef struct GpuTexture NeoGpuTexture;

/* Returned errors are UTF-8 and must be released with neoGpuFreeError. */
NEO_ULTRALIGHT_EXPORT NeoGpuContext* neoGpuCreateContext(char** error);
NEO_ULTRALIGHT_EXPORT void neoGpuDestroyContext(NeoGpuContext* context);
NEO_ULTRALIGHT_EXPORT NeoGpuTexture* neoGpuCreateTexture(
    const NeoGpuContext* context, uint32_t width, uint32_t height, char** error);
NEO_ULTRALIGHT_EXPORT void neoGpuDestroyTexture(NeoGpuTexture* texture);
NEO_ULTRALIGHT_EXPORT uint32_t neoGpuTextureGetWidth(const NeoGpuTexture* texture);
NEO_ULTRALIGHT_EXPORT uint32_t neoGpuTextureGetHeight(const NeoGpuTexture* texture);
NEO_ULTRALIGHT_EXPORT size_t neoGpuTextureGetRowBytes(const NeoGpuTexture* texture);
NEO_ULTRALIGHT_EXPORT size_t neoGpuTextureGetSize(const NeoGpuTexture* texture);
NEO_ULTRALIGHT_EXPORT bool neoGpuTextureUpload(const NeoGpuTexture* texture,
    const void* pixels, size_t size, size_t row_bytes, char** error);
NEO_ULTRALIGHT_EXPORT bool neoGpuTextureReadback(const NeoGpuTexture* texture,
    void* pixels, size_t size, size_t row_bytes, char** error);
NEO_ULTRALIGHT_EXPORT void neoGpuFreeError(char* error);

#ifdef __cplusplus
}
#endif
#endif
