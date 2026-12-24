//! Optional GPU texture transfer support.
//!
//! This module deliberately does not rasterize HTML. litehtml/tiny-skia remain
//! the CPU renderer. The types here provide a Direct3D 12 device and BGRA8
//! texture upload/readback; `gpu_driver` builds the compatible GPUDriver ABI
//! and texture drawing path on top of them.

use core::ffi::{c_char, c_void};
use std::error::Error;
use std::ffi::CString;
use std::fmt;
use std::sync::{Arc, Mutex, mpsc};

pub const BGRA8_BYTES_PER_PIXEL: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuErrorKind {
    NoAdapter,
    Device,
    InvalidInput,
    Gpu,
    Mapping,
    Panic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuError {
    kind: GpuErrorKind,
    message: String,
}

impl GpuError {
    fn new(kind: GpuErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self::new(GpuErrorKind::InvalidInput, message)
    }

    pub fn kind(&self) -> GpuErrorKind {
        self.kind
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for GpuError {}

struct GpuContextInner {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    // wgpu error scopes belong to the Device, not to the calling thread.
    error_scope_lock: Mutex<()>,
}

/// A cloneable Direct3D 12 device/queue context.
///
/// Cloning this value is cheap. Textures retain an internal reference, so they
/// remain valid after all `GpuContext` clones have been dropped.
#[derive(Clone)]
pub struct GpuContext {
    inner: Arc<GpuContextInner>,
}

impl GpuContext {
    /// Initialize Dx12, first requesting a high-performance adapter and then a
    /// fallback adapter. No surface or presentation swapchain is created.
    pub fn new() -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..Default::default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::None,
                force_fallback_adapter: true,
                compatible_surface: None,
            }))
        })
        .ok_or_else(|| {
            GpuError::new(
                GpuErrorKind::NoAdapter,
                "no Direct3D 12 adapter is available (including fallback adapters)",
            )
        })?;
        let adapter_info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("neo-ultralight GPU device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|error| {
            GpuError::new(
                GpuErrorKind::Device,
                format!(
                    "failed to create Direct3D 12 device on '{}': {error}",
                    adapter_info.name
                ),
            )
        })?;

        device.on_uncaptured_error(Box::new(|error| {
            eprintln!("neo-ultralight: uncaptured GPU error: {error}");
        }));
        device.set_device_lost_callback(|reason, message| {
            eprintln!("neo-ultralight: GPU device lost ({reason:?}): {message}");
        });
        Ok(Self {
            inner: Arc::new(GpuContextInner {
                device,
                queue,
                adapter_info,
                error_scope_lock: Mutex::new(()),
            }),
        })
    }

    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.inner.adapter_info
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.inner.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.inner.queue
    }

    pub(crate) fn with_error_scope<T>(
        &self,
        operation: &str,
        f: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        with_error_scopes(&self.inner, operation, || {
            f().map_err(|error| GpuError::new(GpuErrorKind::Gpu, error))
        })
        .map_err(|error| error.message().to_owned())
    }

    /// Create an uninitialized 2D `Bgra8UnormSrgb` texture.
    pub fn create_texture(&self, width: u32, height: u32) -> Result<GpuTexture, GpuError> {
        let layout = TextureLayout::new(
            width,
            height,
            self.device().limits().max_texture_dimension_2d,
        )?;
        let texture = with_error_scopes(&self.inner, "create BGRA8 texture", || {
            Ok(self.device().create_texture(&wgpu::TextureDescriptor {
                label: Some("neo-ultralight BGRA8 texture"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8UnormSrgb,
                usage: wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            }))
        })?;
        Ok(GpuTexture {
            context: self.inner.clone(),
            texture,
            layout,
        })
    }

    /// Create a texture and upload tightly packed BGRA8 pixels.
    pub fn create_texture_from_bgra(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<GpuTexture, GpuError> {
        let texture = self.create_texture(width, height)?;
        texture.upload(pixels)?;
        Ok(texture)
    }
}

#[derive(Clone, Copy, Debug)]
struct TextureLayout {
    width: u32,
    height: u32,
    row_bytes: usize,
    packed_len: usize,
}

impl TextureLayout {
    fn new(width: u32, height: u32, max_dimension: u32) -> Result<Self, GpuError> {
        if width == 0 || height == 0 {
            return Err(GpuError::invalid(
                "texture width and height must both be nonzero",
            ));
        }
        if width > max_dimension || height > max_dimension {
            return Err(GpuError::invalid(format!(
                "texture size {width}x{height} exceeds the device limit of {max_dimension}"
            )));
        }
        let row_bytes = usize::try_from(width)
            .ok()
            .and_then(|width| width.checked_mul(BGRA8_BYTES_PER_PIXEL as usize))
            .ok_or_else(|| GpuError::invalid("texture row size overflows usize"))?;
        let packed_len = row_bytes
            .checked_mul(height as usize)
            .ok_or_else(|| GpuError::invalid("texture byte size overflows usize"))?;
        Ok(Self {
            width,
            height,
            row_bytes,
            packed_len,
        })
    }

    fn extent(self) -> wgpu::Extent3d {
        wgpu::Extent3d {
            width: self.width,
            height: self.height,
            depth_or_array_layers: 1,
        }
    }

    fn required_len(self, stride: usize) -> Result<usize, GpuError> {
        if stride < self.row_bytes {
            return Err(GpuError::invalid(format!(
                "row stride {stride} is smaller than the packed BGRA8 row size {}",
                self.row_bytes
            )));
        }
        stride
            .checked_mul(self.height as usize - 1)
            .and_then(|prefix| prefix.checked_add(self.row_bytes))
            .ok_or_else(|| GpuError::invalid("pixel buffer size overflows usize"))
    }

    fn validate_buffer(self, len: usize, stride: usize) -> Result<(), GpuError> {
        let required = self.required_len(stride)?;
        if len < required {
            return Err(GpuError::invalid(format!(
                "pixel buffer has {len} bytes but {required} are required for {}x{} BGRA8 at stride {stride}",
                self.width, self.height
            )));
        }
        Ok(())
    }

    fn validate_upload_stride(self, stride: usize) -> Result<u32, GpuError> {
        self.validate_buffer(self.required_len(stride)?, stride)?;
        let stride = u32::try_from(stride)
            .map_err(|_| GpuError::invalid("upload row stride exceeds u32"))?;
        // wgpu-core 24 calculates the source offset for unaligned uploads in
        // u32, so a large padded allocation must be rejected before it wraps.
        stride
            .checked_mul(self.height - 1)
            .ok_or_else(|| GpuError::invalid("upload row offset exceeds u32"))?;
        Ok(stride)
    }
}

/// An owned BGRA8 texture with tightly packed upload/readback helpers.
pub struct GpuTexture {
    context: Arc<GpuContextInner>,
    texture: wgpu::Texture,
    layout: TextureLayout,
}

impl GpuTexture {
    pub fn width(&self) -> u32 {
        self.layout.width
    }

    pub fn height(&self) -> u32 {
        self.layout.height
    }

    /// Number of bytes in one tightly packed BGRA8 row.
    pub fn row_bytes(&self) -> usize {
        self.layout.row_bytes
    }

    /// Number of bytes in a tightly packed BGRA8 image.
    pub fn packed_size(&self) -> usize {
        self.layout.packed_len
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        wgpu::TextureFormat::Bgra8UnormSrgb
    }

    pub fn wgpu_texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// Upload a tightly packed BGRA8 image.
    pub fn upload(&self, pixels: &[u8]) -> Result<(), GpuError> {
        self.upload_with_stride(pixels, self.row_bytes())
    }

    /// Upload BGRA8 pixels. `stride` may exceed `width * 4`; padding is ignored.
    /// The final row need not include padding.
    pub fn upload_with_stride(&self, pixels: &[u8], stride: usize) -> Result<(), GpuError> {
        self.layout.validate_buffer(pixels.len(), stride)?;
        let stride = self.layout.validate_upload_stride(stride)?;
        with_error_scopes(&self.context, "upload BGRA8 texture", || {
            self.context.queue.write_texture(
                self.texture.as_image_copy(),
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(self.height()),
                },
                self.layout.extent(),
            );
            // write_texture is staged and starts at the next queue submission.
            self.context.queue.submit(std::iter::empty());
            Ok(())
        })
    }

    /// Read the entire texture into a new tightly packed BGRA8 buffer.
    pub fn readback(&self) -> Result<Vec<u8>, GpuError> {
        let mut pixels = vec![0; self.packed_size()];
        self.readback_into(&mut pixels, self.row_bytes())?;
        Ok(pixels)
    }

    /// Read the entire texture into caller-provided memory.
    ///
    /// Destination padding is preserved and the final row need not include it.
    /// GPU copy rows are padded to `COPY_BYTES_PER_ROW_ALIGNMENT` internally.
    pub fn readback_into(&self, output: &mut [u8], stride: usize) -> Result<(), GpuError> {
        self.layout.validate_buffer(output.len(), stride)?;
        with_error_scopes(&self.context, "read back BGRA8 texture", || {
            self.readback_into_inner(output, stride)
        })
    }

    fn readback_into_inner(&self, output: &mut [u8], stride: usize) -> Result<(), GpuError> {
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
        let padded_stride = self
            .row_bytes()
            .checked_add(alignment - 1)
            .map(|size| size / alignment * alignment)
            .ok_or_else(|| GpuError::invalid("aligned readback stride overflows usize"))?;
        let readback_len = padded_stride
            .checked_mul(self.height() as usize)
            .ok_or_else(|| GpuError::invalid("readback buffer size overflows usize"))?;
        let readback_buffer = self.context.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("neo-ultralight BGRA8 readback buffer"),
            size: readback_len as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder =
            self.context
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("neo-ultralight BGRA8 readback encoder"),
                });
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_stride as u32),
                    rows_per_image: Some(self.height()),
                },
            },
            self.layout.extent(),
        );
        self.context.queue.submit([encoder.finish()]);

        let slice = readback_buffer.slice(..);
        let (sender, receiver) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        let _ = self.context.device.poll(wgpu::Maintain::Wait);
        let map_result = receiver.recv().map_err(|error| {
            GpuError::new(
                GpuErrorKind::Mapping,
                format!("GPU readback callback failed: {error}"),
            )
        })?;
        map_result.map_err(|error| {
            GpuError::new(
                GpuErrorKind::Mapping,
                format!("failed to map GPU readback buffer: {error}"),
            )
        })?;

        let mapped = slice.get_mapped_range();
        for row in 0..self.height() as usize {
            let source = row * padded_stride;
            let destination = row * stride;
            output[destination..destination + self.row_bytes()]
                .copy_from_slice(&mapped[source..source + self.row_bytes()]);
        }
        drop(mapped);
        readback_buffer.unmap();
        Ok(())
    }
}

fn pop_error_scope(context: &GpuContextInner, operation: &str) -> Result<(), GpuError> {
    match pollster::block_on(context.device.pop_error_scope()) {
        Some(error) => Err(GpuError::new(
            GpuErrorKind::Gpu,
            format!("{operation}: {error}"),
        )),
        None => Ok(()),
    }
}

fn with_error_scopes<T>(
    context: &GpuContextInner,
    operation: &str,
    operation_fn: impl FnOnce() -> Result<T, GpuError>,
) -> Result<T, GpuError> {
    let _guard = context
        .error_scope_lock
        .lock()
        .map_err(|_| GpuError::new(GpuErrorKind::Gpu, "GPU error scope lock was poisoned"))?;
    context
        .device
        .push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    context
        .device
        .push_error_scope(wgpu::ErrorFilter::Validation);
    context.device.push_error_scope(wgpu::ErrorFilter::Internal);
    let output = operation_fn();
    let internal = pop_error_scope(context, operation);
    let validation = pop_error_scope(context, operation);
    let out_of_memory = pop_error_scope(context, operation);
    internal?;
    validation?;
    out_of_memory?;
    output
}

fn write_error(error: *mut *mut c_char, value: GpuError) {
    if error.is_null() {
        return;
    }
    let message = value.message().replace('\0', "\\0");
    let message = CString::new(message)
        .expect("NUL characters were escaped")
        .into_raw();
    // SAFETY: Every public C entry point requires `error` to be null or writable.
    unsafe { error.write(message) };
}

fn gpu_ffi<T>(error: *mut *mut c_char, f: impl FnOnce() -> Result<T, GpuError>) -> Option<T> {
    if !error.is_null() {
        // SAFETY: The C caller guarantees a writable error out-parameter.
        unsafe { error.write(std::ptr::null_mut()) };
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(value)) => Some(value),
        Ok(Err(value)) => {
            write_error(error, value);
            None
        }
        Err(_) => {
            write_error(
                error,
                GpuError::new(
                    GpuErrorKind::Panic,
                    "Rust panic during neo-ultralight GPU operation",
                ),
            );
            None
        }
    }
}

fn null_handle(name: &str) -> GpuError {
    GpuError::invalid(format!("{name} must not be null"))
}

/// Create a Dx12 GPU context. On failure returns null and optionally allocates
/// a UTF-8 error string, which must be freed with `neoGpuFreeError`.
///
/// # Safety
/// `error` must be null or point to a writable `*mut c_char`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuCreateContext(error: *mut *mut c_char) -> *mut GpuContext {
    gpu_ffi(error, || {
        GpuContext::new().map(|context| Box::into_raw(Box::new(context)))
    })
    .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `context` must be null or an owned handle returned by `neoGpuCreateContext`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuDestroyContext(context: *mut GpuContext) {
    if !context.is_null() {
        // A driver failure while draining the final queue must not unwind into C.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: The caller transfers ownership of this handle exactly once.
            drop(unsafe { Box::from_raw(context) });
        }));
    }
}

/// Create a BGRA8 texture. Its internal context reference keeps the device alive.
///
/// # Safety
/// `context` must be live. `error` follows the `neoGpuCreateContext` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuCreateTexture(
    context: *const GpuContext,
    width: u32,
    height: u32,
    error: *mut *mut c_char,
) -> *mut GpuTexture {
    gpu_ffi(error, || {
        let context = unsafe { context.as_ref() }.ok_or_else(|| null_handle("context"))?;
        context
            .create_texture(width, height)
            .map(|texture| Box::into_raw(Box::new(texture)))
    })
    .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `texture` must be null or an owned handle returned by `neoGpuCreateTexture`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuDestroyTexture(texture: *mut GpuTexture) {
    if !texture.is_null() {
        // A driver failure while releasing GPU resources must not unwind into C.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: The caller transfers ownership of this handle exactly once.
            drop(unsafe { Box::from_raw(texture) });
        }));
    }
}

/// # Safety
/// `texture` must be null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuTextureGetWidth(texture: *const GpuTexture) -> u32 {
    // SAFETY: The caller guarantees a live texture for this call.
    unsafe { texture.as_ref() }.map_or(0, GpuTexture::width)
}

/// # Safety
/// `texture` must be null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuTextureGetHeight(texture: *const GpuTexture) -> u32 {
    // SAFETY: The caller guarantees a live texture for this call.
    unsafe { texture.as_ref() }.map_or(0, GpuTexture::height)
}

/// Return the packed row size, or zero for a null handle.
///
/// # Safety
/// `texture` must be null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuTextureGetRowBytes(texture: *const GpuTexture) -> usize {
    // SAFETY: The caller guarantees a live texture for this call.
    unsafe { texture.as_ref() }.map_or(0, GpuTexture::row_bytes)
}

/// Return the packed image size, or zero for a null handle.
///
/// # Safety
/// `texture` must be null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuTextureGetSize(texture: *const GpuTexture) -> usize {
    // SAFETY: The caller guarantees a live texture for this call.
    unsafe { texture.as_ref() }.map_or(0, GpuTexture::packed_size)
}

/// Upload BGRA8 pixels. `size` is the readable allocation size and `row_bytes`
/// must be at least `width * 4`. The final row need not include padding.
///
/// # Safety
/// `texture` must be live; `pixels` must be readable for `size` bytes. `error`
/// follows the `neoGpuCreateContext` contract. Handles must not be destroyed concurrently.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuTextureUpload(
    texture: *const GpuTexture,
    pixels: *const c_void,
    size: usize,
    row_bytes: usize,
    error: *mut *mut c_char,
) -> bool {
    gpu_ffi(error, || {
        // SAFETY: The caller guarantees a live texture for this call.
        let texture = unsafe { texture.as_ref() }.ok_or_else(|| null_handle("texture"))?;
        if pixels.is_null() {
            return Err(null_handle("pixels"));
        }
        // SAFETY: The caller guarantees `size` readable bytes.
        let pixels = unsafe { std::slice::from_raw_parts(pixels.cast::<u8>(), size) };
        texture.upload_with_stride(pixels, row_bytes)?;
        Ok(true)
    })
    .unwrap_or(false)
}

/// Read back BGRA8 pixels into caller-provided memory. Destination row padding
/// is left unchanged. `size` must be at least `(height - 1) * row_bytes + width * 4`.
///
/// # Safety
/// `texture` must be live; `pixels` must be writable for `size` bytes. `error`
/// follows the `neoGpuCreateContext` contract. Handles must not be destroyed concurrently.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuTextureReadback(
    texture: *const GpuTexture,
    pixels: *mut c_void,
    size: usize,
    row_bytes: usize,
    error: *mut *mut c_char,
) -> bool {
    gpu_ffi(error, || {
        // SAFETY: The caller guarantees a live texture for this call.
        let texture = unsafe { texture.as_ref() }.ok_or_else(|| null_handle("texture"))?;
        if pixels.is_null() {
            return Err(null_handle("pixels"));
        }
        // SAFETY: The caller guarantees `size` writable bytes. GPU operations do
        // not access `texture` through any other Rust reference in this function.
        let pixels = unsafe { std::slice::from_raw_parts_mut(pixels.cast::<u8>(), size) };
        texture.readback_into(pixels, row_bytes)?;
        Ok(true)
    })
    .unwrap_or(false)
}

/// Free an error string returned through any `neoGpu*` error out-parameter.
///
/// # Safety
/// `error` must be null or a string allocated by this module, freed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn neoGpuFreeError(error: *mut c_char) {
    if !error.is_null() {
        // SAFETY: The caller returns ownership of this exact CString exactly once.
        drop(unsafe { CString::from_raw(error) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_validates_size_and_last_row() {
        assert!(TextureLayout::new(0, 1, 16_384).is_err());
        assert!(TextureLayout::new(1, 0, 16_384).is_err());
        assert!(TextureLayout::new(17, 1, 16).is_err());
        let layout = TextureLayout::new(3, 3, 16).unwrap();
        assert_eq!(layout.row_bytes, 12);
        assert_eq!(layout.packed_len, 36);
        assert_eq!(layout.required_len(12).unwrap(), 36);
        assert_eq!(layout.required_len(16).unwrap(), 44);
        assert!(layout.validate_buffer(43, 16).is_err());
        layout.validate_buffer(44, 16).unwrap();
        assert!(layout.validate_buffer(usize::MAX, 11).is_err());

        let layout = TextureLayout::new(1, 2, 16_384).unwrap();
        assert_eq!(layout.validate_upload_stride(256).unwrap(), 256);
        assert_eq!(
            layout.validate_upload_stride(u32::MAX as usize).unwrap(),
            u32::MAX
        );
        assert!(layout.validate_upload_stride(usize::MAX).is_err());
        let three_rows = TextureLayout::new(1, 3, 16_384).unwrap();
        assert!(
            three_rows
                .validate_upload_stride(u32::MAX as usize)
                .is_err()
        );
    }

    #[test]
    fn c_abi_reports_and_frees_errors() {
        use std::ffi::CStr;

        let mut error = std::ptr::null_mut();
        let texture = unsafe { neoGpuCreateTexture(std::ptr::null(), 1, 1, &mut error) };
        assert!(texture.is_null());
        assert!(!error.is_null());
        let message = unsafe { CStr::from_ptr(error) }.to_str().unwrap();
        assert!(message.contains("context"));
        unsafe { neoGpuFreeError(error) };
        unsafe { neoGpuFreeError(std::ptr::null_mut()) };

        let mut error = std::ptr::null_mut();
        let context = unsafe { neoGpuCreateContext(&mut error) };
        if context.is_null() {
            eprintln!("skipping C ABI live-context test: no adapter");
            unsafe { neoGpuFreeError(error) };
            return;
        }
        assert!(error.is_null());
        let texture = unsafe { neoGpuCreateTexture(context, 1, 2, &mut error) };
        assert!(!texture.is_null());
        assert!(error.is_null());
        assert_eq!(unsafe { neoGpuTextureGetWidth(texture) }, 1);
        assert_eq!(unsafe { neoGpuTextureGetHeight(texture) }, 2);
        assert_eq!(unsafe { neoGpuTextureGetRowBytes(texture) }, 4);
        assert_eq!(unsafe { neoGpuTextureGetSize(texture) }, 8);

        let pixels = [1_u8, 2, 3, 4, 5, 6, 7, 8];
        assert!(!unsafe {
            neoGpuTextureUpload(
                texture,
                pixels.as_ptr().cast(),
                pixels.len() - 1,
                4,
                &mut error,
            )
        });
        assert!(!error.is_null());
        unsafe { neoGpuFreeError(error) };
        unsafe { neoGpuDestroyTexture(texture) };
        unsafe { neoGpuDestroyContext(context) };
    }

    #[test]
    fn bgra8_upload_readback_handles_row_alignment() {
        let context = match GpuContext::new() {
            Ok(context) => context,
            Err(error) if error.kind() == GpuErrorKind::NoAdapter => {
                eprintln!("skipping GPU round-trip test: {error}");
                return;
            }
            Err(error) => panic!("GPU initialization failed: {error}"),
        };
        // Width 3 makes the packed row 12 bytes and the GPU readback row 256.
        let texture = context.create_texture(3, 2).unwrap();
        let source = [
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 90, 91, 92, 93, // row + padding
            21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, // unpadded final row
        ];
        texture.upload_with_stride(&source, 16).unwrap();
        let mut actual = vec![0xa5; 40];
        texture.readback_into(&mut actual, 20).unwrap();
        assert_eq!(&actual[..12], &source[..12]);
        assert_eq!(&actual[12..20], &[0xa5; 8]);
        assert_eq!(&actual[20..32], &source[16..28]);
        assert_eq!(&actual[32..], &[0xa5; 8]);

        // Also exercise an already aligned packed row (64 * 4 == 256).
        let aligned = context
            .create_texture_from_bgra(64, 1, &[0x5a; 64 * 4])
            .unwrap();
        assert_eq!(aligned.readback().unwrap(), vec![0x5a; 64 * 4]);
    }
}
