/* Game-side integration skeleton; not a standalone executable. */
#include <neo_ultralight/gpu.h>

/* Provided by the game's OpenGL renderer. */
extern void glWaitSync(void* sync, unsigned int flags, uint64_t timeout);
extern void glDeleteSync(void* sync);
extern void* glFenceSync(unsigned int condition, unsigned int flags);
extern void glFlush(void);
#define GL_SYNC_GPU_COMMANDS_COMPLETE 0x9117u
#define GL_TIMEOUT_IGNORED UINT64_MAX

/* ui_view is live and has been rendered with ulRendererRender first. */
bool game_sample_opengl_ui(void* ui_view)
{
    char* error = 0;
    NeoGpuFrame frame = neoGpuGetViewFrame(ui_view, &error);
    if (frame.serial == 0 || frame.backend != NEO_GPU_BACKEND_OPENGL) {
        /* Log/copy error before freeing it in production code. */
        neoGpuFreeError(error);
        return false;
    }
    neoGpuFreeError(error);

    /* The producer fence is a real GLsync in the same share group. */
    glWaitSync((void*)(uintptr_t)frame.synchronization, 0, GL_TIMEOUT_IGNORED);
    glDeleteSync((void*)(uintptr_t)frame.synchronization);

    /* game_draw_textured_quad(frame.texture, frame.width, frame.height); */

    /* The release fence is created AFTER the last UI sampling command. */
    void* release = glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0);
    glFlush();
    /* Call on the UI backend's creating thread with its context current. */
    if (!neoGpuOpenGLReleaseFrame(
            ui_view, frame.serial, (uint64_t)(uintptr_t)release, &error)) {
        neoGpuFreeError(error);
        return false;
    }
    return true;
}

/* Vulkan consumption: no CPU copy and no queueWaitIdle in the frame path.
 *
 * VkSemaphoreWaitInfo is NOT needed here. Put the following in the game's
 * VkSubmitInfo / VkSubmitInfo2 for the last submission that samples the UI:
 *
 *   waitSemaphoreCount  = 1;
 *   pWaitSemaphores     = (VkSemaphore*)&frame.synchronization;
 *   pWaitDstStageMask   = &consumer_sampling_stage;
 *   signalSemaphoreCount= 1;
 *   pSignalSemaphores   = (VkSemaphore*)&frame.synchronization;
 *
 * Link VkTimelineSemaphoreSubmitInfo with one wait value frame.wait_value and
 * one signal value frame.release_value. The consumer queue must belong to
 * config.queue_family_index. Query once for every consumption submission,
 * including a static frame.serial; submit in query order on one consumer queue.
 * Each query returns a fresh release_value; signal it exactly once after the
 * submission's final sample. Do not discard an acquired lease without signaling.
 */
