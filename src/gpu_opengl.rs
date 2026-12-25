//! OpenGL 3.3+ shared UI textures on a game's context/share group.
//!
//! CPU-rasterized BGRA is uploaded directly to a native texture. The game
//! samples that texture in its own renderer; neither game pixels nor UI pixels
//! are read back. This does not claim GPU HTML/CSS rasterization.

use core::ffi::{c_char, c_void};
use glow::HasContext as _;
use std::collections::HashMap;
use std::thread::ThreadId;

pub const BACKEND_OPENGL: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OpenGlConfig {
    pub struct_size: u32,
    pub get_proc_address: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
    /// Opaque application token, passed only to `is_current`.
    pub user_context: *mut c_void,
    pub is_current: Option<unsafe extern "C" fn(*mut c_void) -> bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeFrame {
    pub texture_id: u32,
    /// Producer GLsync for one consumer submission; ownership transfers to the game.
    pub sync: u64,
    pub serial: u64,
    pub width: u32,
    pub height: u32,
}

pub struct OpenGlBackend {
    gl: glow::Context,
    is_current: unsafe extern "C" fn(*mut c_void) -> bool,
    user_context: usize,
    owner: ThreadId,
    max_dimension: u32,
    serial: u64,
    views: HashMap<usize, GlView>,
}

// The global registry is a Mutex, and every GL entry point (including Drop)
// checks the owner thread/current context before issuing a GL command. Moving
// the opaque registration between threads does not move GL execution there.
unsafe impl Send for OpenGlBackend {}

struct GlView {
    output: glow::NativeTexture,
    width: u32,
    height: u32,
    latest: NativeFrame,
    pending_releases: u64,
    /// Consumer fences retained after a failed wait, keyed by frame serial.
    returned_fences: Vec<(u64, glow::NativeFence)>,
}

struct State {
    active_texture: i32,
    texture: Option<glow::NativeTexture>,
    unpack_buffer: Option<glow::NativeBuffer>,
    row_length: i32,
    alignment: i32,
    skip_rows: i32,
    skip_pixels: i32,
}

impl State {
    /// # Safety
    /// The current GL context must be valid for every state query.
    unsafe fn capture(gl: &glow::Context) -> Self {
        // SAFETY: The caller guarantees a current context.
        unsafe {
            Self {
                active_texture: gl.get_parameter_i32(glow::ACTIVE_TEXTURE),
                texture: gl.get_parameter_texture(glow::TEXTURE_BINDING_2D),
                unpack_buffer: gl.get_parameter_buffer(glow::PIXEL_UNPACK_BUFFER_BINDING),
                row_length: gl.get_parameter_i32(glow::UNPACK_ROW_LENGTH),
                alignment: gl.get_parameter_i32(glow::UNPACK_ALIGNMENT),
                skip_rows: gl.get_parameter_i32(glow::UNPACK_SKIP_ROWS),
                skip_pixels: gl.get_parameter_i32(glow::UNPACK_SKIP_PIXELS),
            }
        }
    }

    /// # Safety
    /// This must run on the same context where the state was captured.
    unsafe fn restore(self, gl: &glow::Context) {
        // SAFETY: All handles are borrowed GL state and remain owned by the host.
        unsafe {
            gl.active_texture(self.active_texture as u32);
            gl.bind_texture(glow::TEXTURE_2D, self.texture);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, self.unpack_buffer);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, self.row_length);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, self.alignment);
            gl.pixel_store_i32(glow::UNPACK_SKIP_ROWS, self.skip_rows);
            gl.pixel_store_i32(glow::UNPACK_SKIP_PIXELS, self.skip_pixels);
        }
    }
}

fn dimension(value: u32, max: u32) -> Result<i32, String> {
    if value == 0 || value > max || value > i32::MAX as u32 {
        return Err(format!(
            "invalid OpenGL texture dimension {value} (limit {max})"
        ));
    }
    Ok(value as i32)
}

fn upload_layout(width: u32, height: u32, row_bytes: usize, len: usize) -> Result<usize, String> {
    let packed = (width as usize)
        .checked_mul(4)
        .ok_or_else(|| "texture row size overflows usize".to_owned())?;
    if height == 0 || row_bytes < packed || row_bytes % 4 != 0 || row_bytes / 4 > i32::MAX as usize
    {
        return Err(format!(
            "OpenGL row_bytes must be a multiple of 4 and at least {packed}"
        ));
    }
    let required = row_bytes
        .checked_mul(height as usize - 1)
        .and_then(|prefix| prefix.checked_add(packed))
        .ok_or_else(|| "texture buffer size overflows usize".to_owned())?;
    if len < required {
        return Err(format!(
            "pixel buffer has {len} bytes; {required} are required"
        ));
    }
    Ok(required)
}

impl OpenGlBackend {
    pub(crate) fn check_current(&self) -> Result<(), String> {
        if std::thread::current().id() != self.owner {
            return Err("OpenGL backend called from a thread other than its creator".into());
        }
        // SAFETY: The opaque token is only returned to the application callback.
        if unsafe { (self.is_current)(self.user_context as *mut c_void) } {
            Ok(())
        } else {
            Err("OpenGL context is not current on the calling thread".into())
        }
    }

    fn check_error(&self, operation: &str) -> Result<(), String> {
        // SAFETY: Every public operation has checked the current context.
        let error = unsafe { self.gl.get_error() };
        if error == glow::NO_ERROR {
            Ok(())
        } else {
            Err(format!(
                "{operation} failed with OpenGL error 0x{error:04x}"
            ))
        }
    }

    /// # Safety
    /// The caller established a current GL context. `row_bytes` is validated.
    unsafe fn bind_upload_state(&self, row_bytes: usize) {
        // SAFETY: The caller checked the context and upload row stride.
        unsafe {
            self.gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            self.gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            self.gl.pixel_store_i32(glow::UNPACK_SKIP_ROWS, 0);
            self.gl.pixel_store_i32(glow::UNPACK_SKIP_PIXELS, 0);
            self.gl
                .pixel_store_i32(glow::UNPACK_ROW_LENGTH, (row_bytes / 4) as i32);
        }
    }

    fn create_view(&self, width: u32, height: u32) -> Result<GlView, String> {
        let w = dimension(width, self.max_dimension)?;
        let h = dimension(height, self.max_dimension)?;
        // SAFETY: The caller checked the context; this name is backend-owned.
        unsafe {
            let texture = self.gl.create_texture()?;
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (parameter, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                self.gl
                    .tex_parameter_i32(glow::TEXTURE_2D, parameter, value as i32);
            }
            self.gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                w,
                h,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            if let Err(error) = self.check_error("glTexImage2D") {
                self.gl.delete_texture(texture);
                return Err(error);
            }
            Ok(GlView {
                output: texture,
                width,
                height,
                latest: NativeFrame::default(),
                pending_releases: 0,
                returned_fences: Vec::new(),
            })
        }
    }

    pub fn render(
        &mut self,
        key: usize,
        width: u32,
        height: u32,
        pixels: &[u8],
        row_bytes: usize,
    ) -> Result<NativeFrame, String> {
        self.check_current()?;
        if key == 0 {
            return Err("view key must not be zero".into());
        }
        let _ = upload_layout(width, height, row_bytes, pixels.len())?;
        // SAFETY: `check_current` established the context for this entire call.
        let state = unsafe { State::capture(&self.gl) };
        let result = self.render_inner(key, width, height, pixels, row_bytes);
        // SAFETY: Restore on success and every ordinary failure path.
        unsafe { state.restore(&self.gl) };
        result
    }

    fn render_inner(
        &mut self,
        key: usize,
        width: u32,
        height: u32,
        pixels: &[u8],
        row_bytes: usize,
    ) -> Result<NativeFrame, String> {
        if self
            .views
            .get(&key)
            .is_some_and(|view| view.pending_releases != 0)
        {
            return Err("an OpenGL consumer submission has not returned its release fence".into());
        }
        if self
            .views
            .get(&key)
            .is_none_or(|view| view.width != width || view.height != height)
        {
            self.destroy_view_inner(key)?;
            unsafe { self.bind_upload_state(row_bytes) };
            self.views.insert(key, self.create_view(width, height)?);
        }
        let serial = self
            .serial
            .checked_add(1)
            .ok_or_else(|| "OpenGL frame serial exhausted".to_owned())?;
        let output = self.views.get(&key).expect("view was inserted").output;
        // SAFETY: `row_bytes` was validated and the context is current.
        unsafe { self.bind_upload_state(row_bytes) };
        // SAFETY: The upload state selects client memory, not a host PBO.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(output));
            self.gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                width as i32,
                height as i32,
                glow::BGRA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(pixels)),
            );
            let fence = self.gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0)?;
            if fence.0.is_null() {
                return Err("glFenceSync returned a null GLsync".into());
            }
            // Flush AFTER fence creation when sharing it with another context.
            self.gl.flush();
            if let Err(error) = self.check_error("OpenGL shared-frame upload") {
                self.gl.delete_sync(fence);
                return Err(error);
            }
            let view = self.views.get_mut(&key).expect("view was inserted");
            // SAFETY: No pending consumer exists here, and `frame` clears the
            // stored handle whenever it transfers ownership to the game.
            let previous_sync = view.latest.sync;
            if let Some(pointer) = std::ptr::NonNull::new(previous_sync as usize as *mut c_void) {
                self.gl.delete_sync(native_fence(pointer.as_ptr()));
            }
            view.latest = NativeFrame {
                texture_id: output.0.get(),
                sync: fence.0 as usize as u64,
                serial,
                width,
                height,
            };
        }
        self.serial = serial;
        Ok(self.views.get(&key).expect("view was inserted").latest)
    }

    /// Create one consumer lease for the latest content without uploading again.
    /// Every call returns a fresh producer fence, including for a static serial.
    pub fn frame(&mut self, key: usize) -> Result<NativeFrame, String> {
        self.check_current()?;
        let (pending, previous_sync, mut frame) = {
            let view = self
                .views
                .get(&key)
                .ok_or_else(|| "no OpenGL frame for this View".to_owned())?;
            if view.latest.serial == 0 {
                return Err("the View has not produced an OpenGL frame".into());
            }
            let pending = view
                .pending_releases
                .checked_add(1)
                .ok_or_else(|| "OpenGL consumer lease count exhausted".to_owned())?;
            (pending, view.latest.sync, view.latest)
        };
        // SAFETY: A new fence orders this consumer after all producer commands
        // already issued on this context. It is independent of prior leases.
        unsafe {
            let fence = self.gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0)?;
            if fence.0.is_null() {
                return Err("glFenceSync returned a null GLsync".into());
            }
            frame.sync = fence.0 as usize as u64;
            self.gl.flush();
            if let Err(error) = self.check_error("OpenGL consumer lease") {
                self.gl.delete_sync(fence);
                return Err(error);
            }
            if let Some(pointer) = std::ptr::NonNull::new(previous_sync as usize as *mut c_void) {
                self.gl.delete_sync(native_fence(pointer.as_ptr()));
            }
        }
        let view = self.views.get_mut(&key).expect("the View was checked");
        view.latest.sync = 0;
        view.pending_releases = pending;
        Ok(frame)
    }

    /// Wait on the consumer's fence on the GPU and reclaim it. No CPU wait.
    pub fn release_frame(&mut self, key: usize, serial: u64, sync: u64) -> Result<(), String> {
        self.check_current()?;
        let (fence, pending) = {
            let view = self
                .views
                .get_mut(&key)
                .ok_or_else(|| "unknown OpenGL View".to_owned())?;
            if let Some(index) = view
                .returned_fences
                .iter()
                .position(|(value, _)| *value == serial)
            {
                (
                    view.returned_fences.swap_remove(index).1,
                    view.pending_releases,
                )
            } else {
                if view.pending_releases == 0 || serial == 0 || view.latest.serial != serial {
                    return Err("OpenGL release serial does not match the outstanding frame".into());
                }
                let pointer = std::ptr::NonNull::new(sync as usize as *mut c_void)
                    .ok_or_else(|| "OpenGL release fence must not be null".to_owned())?;
                // SAFETY: The caller transfers one live fence from this share group.
                (native_fence(pointer.as_ptr()), view.pending_releases)
            }
        };
        // SAFETY: The fence is live and owned by this backend. glWaitSync never
        // blocks the CPU; deleting after a successful wait preserves the wait.
        unsafe { self.gl.wait_sync(fence, 0, glow::TIMEOUT_IGNORED) };
        let error = unsafe { self.gl.get_error() };
        if error != glow::NO_ERROR {
            if let Some(view) = self.views.get_mut(&key) {
                view.returned_fences.push((serial, fence));
            }
            return Err(format!(
                "glWaitSync(release) failed with OpenGL error 0x{error:04x}"
            ));
        }
        unsafe { self.gl.delete_sync(fence) };
        if let Some(view) = self.views.get_mut(&key) {
            view.pending_releases = pending - 1;
        }
        Ok(())
    }

    pub fn destroy_view(&mut self, key: usize) -> Result<(), String> {
        self.check_current()?;
        self.destroy_view_inner(key)
    }

    fn destroy_view_inner(&mut self, key: usize) -> Result<(), String> {
        let Some(view) = self.views.remove(&key) else {
            return Ok(());
        };
        // SAFETY: The caller guarantees all external sampling has finished.
        // GL defers texture storage destruction until existing uses complete.
        unsafe {
            self.gl.delete_texture(view.output);
            if let Some(pointer) = std::ptr::NonNull::new(view.latest.sync as usize as *mut c_void)
            {
                self.gl.delete_sync(native_fence(pointer.as_ptr()));
            }
            for (_, fence) in view.returned_fences {
                self.gl.delete_sync(fence);
            }
        }
        Ok(())
    }
}

impl Drop for OpenGlBackend {
    fn drop(&mut self) {
        if std::thread::current().id() != self.owner {
            return;
        }
        // Context loss during application teardown is handled by the context.
        // SAFETY: The application callback receives only its opaque token.
        if !unsafe { (self.is_current)(self.user_context as *mut c_void) } {
            return;
        }
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for key in self.views.keys().copied().collect::<Vec<_>>() {
                let _ = self.destroy_view_inner(key);
            }
        }));
    }
}

/// Create a backend using a current desktop OpenGL 3.3+ context.
///
/// # Safety
/// The callbacks must resolve/check the same live context. All calls must be
/// made on the creating thread. Sampling from another context requires it to be
/// in the same share group and use the documented producer/consumer fences.
/// The context and share group must outlive this backend and its borrowed frames.
pub unsafe fn create(config: &OpenGlConfig) -> Result<Box<OpenGlBackend>, String> {
    if config.struct_size as usize != size_of::<OpenGlConfig>() {
        return Err("OpenGlConfig.struct_size does not match the ABI".into());
    }
    let loader = config
        .get_proc_address
        .ok_or_else(|| "get_proc_address must not be null".to_owned())?;
    let is_current = config
        .is_current
        .ok_or_else(|| "is_current must not be null".to_owned())?;
    // SAFETY: The caller guarantees this callback describes the current context.
    if !unsafe { is_current(config.user_context) } {
        return Err("OpenGL context is not current on the calling thread".to_owned());
    }
    let gl = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: The application's loader is valid for its current context.
        unsafe { glow::Context::from_loader_function_cstr(|name| loader(name.as_ptr())) }
    }))
    .map_err(|_| "failed to load a valid OpenGL context".to_owned())?;
    // SAFETY: The loader created a context-specific function table.
    let (major, minor, max_dimension) = unsafe {
        (
            gl.get_parameter_i32(glow::MAJOR_VERSION),
            gl.get_parameter_i32(glow::MINOR_VERSION),
            gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE),
        )
    };
    if major < 3 || (major == 3 && minor < 3) {
        return Err(format!(
            "OpenGL 3.3 is required; the context reports {major}.{minor}"
        ));
    }
    if max_dimension <= 0 {
        return Err("OpenGL reported an invalid maximum texture size".into());
    }
    Ok(Box::new(OpenGlBackend {
        gl,
        is_current,
        user_context: config.user_context as usize,
        owner: std::thread::current().id(),
        max_dimension: max_dimension as u32,
        serial: 0,
        views: HashMap::new(),
    }))
}

fn native_fence(pointer: *mut c_void) -> glow::NativeFence {
    glow::NativeFence(pointer.cast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_layout_accepts_an_unpadded_last_row() {
        assert_eq!(upload_layout(3, 2, 16, 28).unwrap(), 28);
        assert!(upload_layout(3, 2, 16, 27).is_err());
        assert!(upload_layout(3, 2, 12, 24).is_ok());
        assert!(upload_layout(3, 2, 13, 28).is_err());
        assert!(upload_layout(3, 0, 12, 0).is_err());
    }

    #[test]
    fn dimensions_reject_zero_and_oversized_textures() {
        assert_eq!(dimension(16, 16).unwrap(), 16);
        assert!(dimension(0, 16).is_err());
        assert!(dimension(17, 16).is_err());
    }

    #[test]
    fn native_texture_handle_is_u32() {
        assert_eq!(size_of::<glow::NativeTexture>(), 4);
    }
}
