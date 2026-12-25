//! Native in-process GPU backends and the game-facing shared-frame C ABI.

#[cfg(any(feature = "opengl", feature = "vulkan"))]
use crate::types::{ULBitmapFormat, ULRect};
use crate::types::{ULRenderTarget, ULView};
use core::ffi::c_char;
use std::ffi::CString;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, TryLockError};

pub const NEO_GPU_BACKEND_DX12: u32 = 0;
pub const NEO_GPU_BACKEND_OPENGL: u32 = 1;
pub const NEO_GPU_BACKEND_VULKAN: u32 = 2;

/// Backend-independent native UI frame. Only fields for `backend` are set.
/// Images/textures are borrowed; OpenGL producer fences have one owner.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NeoGpuFrame {
    pub struct_size: u32,
    pub backend: u32,
    pub view_key: usize,
    /// GL texture name (GLuint) / Vulkan VkImage.
    pub texture: u64,
    /// Producer GLsync / shared timeline VkSemaphore.
    pub synchronization: u64,
    /// Vulkan timeline value the game waits for before sampling.
    pub wait_value: u64,
    /// Vulkan timeline value the game signals after its sampling submission.
    pub release_value: u64,
    /// Borrowed VkImageView (GL: zero).
    pub image_view: u64,
    /// `VK_FORMAT_B8G8R8A8_UNORM` (GL: zero; the texture is RGBA8).
    pub format: u32,
    pub width: u32,
    pub height: u32,
    /// Monotonically increasing frame number within this backend registration.
    pub serial: u64,
}

enum NativeDriver {
    #[cfg(feature = "dx12")]
    Wgpu,
    #[cfg(feature = "opengl")]
    OpenGl(Box<crate::gpu_opengl::OpenGlBackend>),
    #[cfg(feature = "vulkan")]
    Vulkan(Box<crate::gpu_vulkan::VulkanBackend>),
}

static DRIVER: LazyLock<Mutex<Option<NativeDriver>>> = LazyLock::new(|| Mutex::new(None));
static GENERATION: AtomicU64 = AtomicU64::new(0);
static DISABLE_PENDING: AtomicBool = AtomicBool::new(false);
static DEFERRED_DESTROY: LazyLock<Mutex<Vec<DestroyRequest>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

#[derive(Clone, Copy)]
struct DestroyRequest {
    key: usize,
    generation: u64,
}

pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

fn lock() -> Result<MutexGuard<'static, Option<NativeDriver>>, String> {
    DRIVER.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => "native GPU driver is busy or re-entered".into(),
        TryLockError::Poisoned(_) => "native GPU driver lock was poisoned".into(),
    })
}

fn install(driver: NativeDriver) -> Result<(), String> {
    let start_generation = generation();
    let previous = lock()?.take();
    // Changing backend invalidates the cached legacy generation as well.
    GENERATION.fetch_add(1, Ordering::AcqRel);
    #[cfg(feature = "dx12")]
    if !matches!(&driver, NativeDriver::Wgpu) {
        crate::gpu_driver::retire_legacy_driver()?;
    }
    // Never invoke host is_current callbacks or device teardown under DRIVER.
    drop(previous);
    // A disable re-entered from teardown must cancel the outer installation.
    if DISABLE_PENDING.load(Ordering::Acquire) || generation() != start_generation + 1 {
        return Err("native GPU installation was cancelled by a disable request".into());
    }
    let mut current = lock()?;
    *current = Some(driver);
    GENERATION.fetch_add(1, Ordering::AcqRel);
    drop(current);
    drain_deferred();
    Ok(())
}

fn uninstall() {
    let requested = DISABLE_PENDING.swap(false, Ordering::AcqRel);
    let previous = match DRIVER.try_lock() {
        Ok(mut current) => current.take(),
        Err(_) => {
            if requested {
                GENERATION.fetch_add(1, Ordering::AcqRel);
                // The old driver is still installed: retry removal on the next
                // public operation, and invalidate any concurrent installation.
                DISABLE_PENDING.store(true, Ordering::Release);
            }
            return;
        }
    };
    // Dropping after unlocking permits a callback to queue another request.
    drop(previous);
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

pub(crate) fn accelerated_available() -> bool {
    if DISABLE_PENDING.load(Ordering::Acquire) {
        uninstall();
    }
    let native = DRIVER.try_lock().map_or(true, |driver| driver.is_some());
    #[cfg(feature = "dx12")]
    {
        native || crate::gpu_driver::legacy_available()
    }
    #[cfg(not(feature = "dx12"))]
    {
        native
    }
}

pub(crate) fn render_cpu_view(
    view: ULView,
    width: u32,
    height: u32,
    pixels: &[u8],
    row_bytes: usize,
) -> Result<ULRenderTarget, String> {
    if view.is_null() {
        return Err("view must not be null".into());
    }
    if DISABLE_PENDING.load(Ordering::Acquire) {
        uninstall();
    }
    drain_deferred();
    let mut current = lock()?;
    #[cfg(feature = "dx12")]
    if matches!(current.as_mut(), Some(NativeDriver::Wgpu) | None) {
        drop(current);
        return crate::gpu_driver::render_cpu_view(view, width, height, pixels, row_bytes);
    }
    #[cfg(any(feature = "opengl", feature = "vulkan"))]
    {
        let key = view as usize;
        let generation = generation();
        let texture_id = match current.as_mut() {
            #[cfg(feature = "opengl")]
            Some(NativeDriver::OpenGl(driver)) => {
                driver
                    .render(key, width, height, pixels, row_bytes)?
                    .texture_id
            }
            #[cfg(feature = "vulkan")]
            Some(NativeDriver::Vulkan(driver)) => {
                // A raw VkImage does not fit the legacy u32 texture ID. Query its
                // full native handle with neoGpuGetViewFrame instead.
                driver.render(key, width, height, pixels, row_bytes)?;
                0
            }
            None => return Err("no native GPU driver is registered".into()),
            #[allow(unreachable_patterns)]
            _ => return Err("the native GPU backend is unavailable".into()),
        };
        let destroyed = DEFERRED_DESTROY.lock().is_ok_and(|requests| {
            requests
                .iter()
                .any(|request| request.key == key && request.generation == generation)
        });
        drop(current);
        drain_deferred();
        if destroyed {
            return Err("View was destroyed by a native GPU callback".into());
        }
        Ok(ULRenderTarget {
            is_empty: false,
            width,
            height,
            texture_id,
            texture_width: width,
            texture_height: height,
            texture_format: ULBitmapFormat::Bgra8UnormSrgb as u32,
            uv_coords: ULRect {
                left: 0.0,
                top: 0.0,
                right: 1.0,
                bottom: 1.0,
            },
            render_buffer_id: 0,
        })
    }
    #[cfg(not(any(feature = "opengl", feature = "vulkan")))]
    {
        Err("no native GPU driver is registered".into())
    }
}

pub(crate) fn destroy_cpu_view(view: ULView) {
    if view.is_null() {
        return;
    }
    let request = DestroyRequest {
        key: view as usize,
        generation: generation(),
    };
    if let Ok(mut requests) = DEFERRED_DESTROY.lock() {
        if !requests
            .iter()
            .any(|item| item.key == request.key && item.generation == request.generation)
        {
            requests.push(request);
        }
    }
    drain_deferred();
}

fn drain_deferred() {
    let Ok(mut requests) = DEFERRED_DESTROY.try_lock() else {
        return;
    };
    if requests.is_empty() {
        return;
    }
    let request_generation = generation();
    let mut pending = std::mem::take(&mut *requests);
    pending.retain(|request| request.generation == request_generation);
    drop(requests);
    let mut current = match DRIVER.try_lock() {
        Ok(current) => current,
        Err(_) => {
            if let Ok(mut requests) = DEFERRED_DESTROY.lock() {
                requests.extend(pending);
            }
            return;
        }
    };
    let mut retry = Vec::new();
    #[cfg(feature = "dx12")]
    let mut legacy = Vec::new();
    for request in pending {
        if request.generation != generation() {
            continue;
        }
        let result: Result<(), String> = match current.as_mut() {
            #[cfg(feature = "opengl")]
            Some(NativeDriver::OpenGl(driver)) => driver.destroy_view(request.key),
            #[cfg(feature = "vulkan")]
            Some(NativeDriver::Vulkan(driver)) => driver.destroy_view(request.key),
            #[cfg(feature = "dx12")]
            Some(NativeDriver::Wgpu) => {
                legacy.push(request.key);
                Ok(())
            }
            None => {
                #[cfg(feature = "dx12")]
                legacy.push(request.key);
                Ok(())
            }
            #[allow(unreachable_patterns)]
            Some(_) => Ok(()),
        };
        if let Err(error) = result {
            retry.push(request);
            crate::platform::log(1, &error);
        }
    }
    drop(current);
    #[cfg(feature = "dx12")]
    for key in legacy {
        crate::gpu_driver::destroy_cpu_view(key as ULView);
    }
    if !retry.is_empty() {
        if let Ok(mut requests) = DEFERRED_DESTROY.lock() {
            requests.extend(retry);
        }
    }
}

/// Keep legacy external-GPUDriver registration authoritative for View rendering.
pub(crate) fn legacy_changed() {
    uninstall();
}

fn write_error(error: *mut *mut c_char, message: String) {
    if error.is_null() {
        return;
    }
    let message = CString::new(message.replace('\0', "\\0")).expect("NUL was escaped");
    // SAFETY: The caller guarantees a writable error out-pointer.
    unsafe { error.write(message.into_raw()) };
}

fn ffi<T: Default>(error: *mut *mut c_char, f: impl FnOnce() -> Result<T, String>) -> T {
    if !error.is_null() {
        // SAFETY: The caller guarantees a writable error out-pointer.
        unsafe { error.write(ptr::null_mut()) };
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(value)) => value,
        Ok(Err(message)) => {
            write_error(error, message);
            T::default()
        }
        Err(_) => {
            write_error(error, "Rust panic in native GPU backend".into());
            T::default()
        }
    }
}

/// Select the built-in DX12/wgpu backend.
///
/// # Safety
/// `error` must be null or a writable `char*` out-pointer.
#[cfg(feature = "dx12")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuDriverUseWgpu(error: *mut *mut c_char) -> bool {
    ffi(error, || {
        crate::gpu_driver::use_wgpu()?;
        if let Err(error) = install(NativeDriver::Wgpu) {
            crate::gpu_driver::disable_legacy_driver();
            return Err(error);
        }
        Ok(true)
    })
}

/// Create an OpenGL backend on the game's current context.
///
/// # Safety
/// `config` and its callbacks must meet `OpenGlConfig`'s context contract.
#[cfg(feature = "opengl")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuUseOpenGL(
    config: *const crate::gpu_opengl::OpenGlConfig,
    error: *mut *mut c_char,
) -> bool {
    ffi(error, || {
        let config =
            unsafe { config.as_ref() }.ok_or_else(|| "config must not be null".to_owned())?;
        // SAFETY: The config's callback and context contract is forwarded.
        let driver = unsafe { crate::gpu_opengl::create(config) }?;
        install(NativeDriver::OpenGl(driver))?;
        Ok(true)
    })
}

/// Create a Vulkan backend borrowing the game's device and queue.
///
/// # Safety
/// `config` and all borrowed handles must meet `VulkanConfig`'s contract.
#[cfg(feature = "vulkan")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuUseVulkan(
    config: *const crate::gpu_vulkan::VulkanConfig,
    error: *mut *mut c_char,
) -> bool {
    ffi(error, || {
        let config =
            unsafe { config.as_ref() }.ok_or_else(|| "config must not be null".to_owned())?;
        // SAFETY: The config's native-device ownership and queue contract is forwarded.
        let driver = unsafe { crate::gpu_vulkan::create(config) }?;
        install(NativeDriver::Vulkan(driver))?;
        Ok(true)
    })
}

/// Disable the native/legacy driver. All borrowed frames must no longer be in
/// use. A re-entrant request is deferred to the next public GPU operation.
#[unsafe(no_mangle)]
pub extern "C" fn neoGpuDriverDisable() {
    DISABLE_PENDING.store(true, Ordering::Release);
    #[cfg(feature = "dx12")]
    crate::gpu_driver::disable_legacy_driver();
    uninstall();
}

/// Query a native frame lease for one game consumption submission.
/// Repeated queries for static content are valid, but every lease must be
/// released. GL queries create fences; Vulkan queries reserve release values.
/// Query and submit consumption in the same order, on one consumer queue.
/// This never rasterizes/uploads and does not block on the GPU.
///
/// # Safety
/// `view` must be live; `error` must be null or writable. Follow the selected
/// backend's ownership and synchronization contract in `docs/GPU_BACKENDS.md`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuGetViewFrame(view: ULView, error: *mut *mut c_char) -> NeoGpuFrame {
    ffi(error, || {
        if view.is_null() {
            return Err("view must not be null".into());
        }
        #[cfg(any(feature = "opengl", feature = "vulkan"))]
        let key = view as usize;
        drain_deferred();
        let mut current = lock()?;
        match current.as_mut() {
            #[cfg(feature = "opengl")]
            Some(NativeDriver::OpenGl(driver)) => {
                let frame = driver.frame(key)?;
                Ok(NeoGpuFrame {
                    struct_size: size_of::<NeoGpuFrame>() as u32,
                    view_key: key,
                    backend: NEO_GPU_BACKEND_OPENGL,
                    texture: frame.texture_id as u64,
                    synchronization: frame.sync,
                    serial: frame.serial,
                    width: frame.width,
                    height: frame.height,
                    ..Default::default()
                })
            }
            #[cfg(feature = "vulkan")]
            Some(NativeDriver::Vulkan(driver)) => {
                let frame = driver.frame(key)?;
                Ok(NeoGpuFrame {
                    struct_size: size_of::<NeoGpuFrame>() as u32,
                    view_key: key,
                    backend: NEO_GPU_BACKEND_VULKAN,
                    texture: frame.image,
                    synchronization: frame.semaphore,
                    wait_value: frame.wait_value,
                    release_value: frame.release_value,
                    image_view: frame.image_view,
                    format: frame.format,
                    serial: frame.serial,
                    width: frame.width,
                    height: frame.height,
                    ..Default::default()
                })
            }
            #[cfg(feature = "dx12")]
            Some(NativeDriver::Wgpu) => {
                Err("DX12 has no native shared-frame handle; use OpenGL or Vulkan".into())
            }
            None => Err("no native GPU driver is registered".into()),
        }
    })
}

/// Give the producer the consumer's completion fence for an OpenGL frame.
/// This performs `glWaitSync` on the GPU and deletes the consumer fence; it
/// never performs `glClientWaitSync`, `glFinish`, or any pixel readback.
///
/// # Safety
/// Called on the backend creation thread with its context current. `sync`
/// must be a live, not-yet-deleted GLsync in the same share group, signaled by
/// the game after its last sample of `serial`. Ownership transfers here once.
#[cfg(feature = "opengl")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuOpenGLReleaseFrame(
    view: ULView,
    serial: u64,
    sync: u64,
    error: *mut *mut c_char,
) -> bool {
    ffi(error, || {
        if view.is_null() {
            return Err("view must not be null".into());
        }
        let mut current = lock()?;
        match current.as_mut() {
            Some(NativeDriver::OpenGl(driver)) => {
                driver.release_frame(view as usize, serial, sync)?;
                Ok(true)
            }
            _ => Err("the active native backend is not OpenGL".into()),
        }
    })
}

/// Free an error string returned by any native GPU API.
///
/// # Safety
/// `error` must be null or an unconsumed string allocated by this library.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuFreeError(error: *mut c_char) {
    if !error.is_null() {
        // SAFETY: The caller transfers the CString allocated by this library.
        drop(unsafe { CString::from_raw(error) });
    }
}

/// Legacy name: disables either the native/wgpu or external legacy driver.
#[unsafe(no_mangle)]
pub extern "C" fn neoGpuDriverDisableWgpu() {
    neoGpuDriverDisable();
}
