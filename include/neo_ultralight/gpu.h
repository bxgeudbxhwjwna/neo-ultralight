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

#include <Ultralight/CAPI/CAPI_Types.h>

/* Use the Vulkan SDK when available, without requiring it for OpenGL-only
 * consumers. VK_USE_64_BIT_PTR_DEFINES=1 matches ash on every target. */
#ifndef VK_USE_64_BIT_PTR_DEFINES
#define VK_USE_64_BIT_PTR_DEFINES 1
#endif
#if defined(__has_include)
#if __has_include(<vulkan/vulkan.h>)
#include <vulkan/vulkan.h>
#endif
#endif
#ifndef VK_VERSION_1_0
typedef struct VkInstance_T* VkInstance;
typedef uint64_t VkPhysicalDevice;
typedef struct VkDevice_T* VkDevice;
typedef struct VkQueue_T* VkQueue;
#if defined(_WIN32)
#define NEO_GPU_VKAPI_PTR __stdcall
#else
#define NEO_GPU_VKAPI_PTR
#endif
typedef void(NEO_GPU_VKAPI_PTR* NeoGpuVoidFunction)(void);
typedef NeoGpuVoidFunction(NEO_GPU_VKAPI_PTR* NeoGpuGetInstanceProcAddress)(
    VkInstance instance, const char* name);
#else
typedef PFN_vkGetInstanceProcAddr NeoGpuGetInstanceProcAddress;
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* Optional native shared UI frames; build with --features opengl,vulkan.
 * HTML is still CPU-rasterized. "Zero-copy" here means the game samples the
 * native UI texture/image directly: there is no GPU-to-CPU readback and no
 * CPU composition of the game's pixels. All handles are in-process.
 */
#define NEO_GPU_BACKEND_DX12 0u
#define NEO_GPU_BACKEND_OPENGL 1u
#define NEO_GPU_BACKEND_VULKAN 2u

typedef struct NeoGpuFrame {
    uint32_t struct_size;
    uint32_t backend;
    uintptr_t view_key;
    uint64_t texture;         /* Borrowed GLuint / VkImage. */
    uint64_t synchronization; /* Producer GLsync / timeline VkSemaphore. */
    uint64_t wait_value;      /* Vulkan: wait before sampling. */
    uint64_t release_value;   /* Vulkan: signal after last sample. */
    uint64_t image_view;      /* Borrowed VkImageView, or zero for GL. */
    uint32_t format;          /* VK_FORMAT_B8G8R8A8_UNORM, or zero for GL. */
    uint32_t width;
    uint32_t height;
    uint64_t serial;
} NeoGpuFrame;

typedef const void* (*NeoGpuGetProcAddress)(const char* name);
typedef bool (*NeoGpuOpenGLIsCurrent)(void* user_context);

typedef struct NeoOpenGLConfig {
    uint32_t struct_size;
    NeoGpuGetProcAddress get_proc_address;
    void* user_context;
    NeoGpuOpenGLIsCurrent is_current;
} NeoOpenGLConfig;

typedef struct NeoVulkanConfig {
    uint32_t struct_size;
    VkInstance instance;
    VkPhysicalDevice physical_device;
    VkDevice device;
    VkQueue queue;
    uint32_t queue_family_index;
    NeoGpuGetInstanceProcAddress get_instance_proc_addr;
} NeoVulkanConfig;

/* Initialize with sizeof(config) and native game handles/callbacks. */
NEO_ULTRALIGHT_EXPORT bool neoGpuUseOpenGL(const NeoOpenGLConfig* config, char** error);
NEO_ULTRALIGHT_EXPORT bool neoGpuUseVulkan(const NeoVulkanConfig* config, char** error);

/* Render a dirty View with ulRendererRender/ulRendererRenderOnly before this.
 * This only queries the cached frame; it does not rasterize or upload again.
 * For GL, every query creates a consumer lease with its own producer fence.
 * Return its consumer fence exactly once, even when reusing a static serial.
 */
NEO_ULTRALIGHT_EXPORT NeoGpuFrame neoGpuGetViewFrame(ULView view, char** error);

/* GL: after the last sample, return a consumer glFenceSync and serial. The UI
 * producer issues glWaitSync (GPU wait) and deletes that consumer fence. No
 * glFinish/glClientWaitSync is performed. A new frame cannot upload before
 * its predecessor's consumer leases have been returned.
 */
NEO_ULTRALIGHT_EXPORT bool neoGpuOpenGLReleaseFrame(
    ULView view, uint64_t serial, uint64_t sync, char** error);
NEO_ULTRALIGHT_EXPORT void neoGpuDriverDisable(void);

/* Optional Direct3D 12 BGRA8 transfer API; build Rust with --features dx12. */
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
