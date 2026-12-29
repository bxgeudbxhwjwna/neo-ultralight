//! neo-ultralight: embeddable HTML UI with an Ultralight 2.0-compatible C ABI.
//!
//! All returned owned handles must be released by their matching `ulDestroy*`
//! function. Handles documented as borrowed remain owned by their parent.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod bitmap;
#[cfg(all(feature = "html", feature = "javascript"))]
mod browser;
pub mod buffer;
pub mod config;
#[cfg(feature = "html")]
pub mod document;
pub mod events;
#[cfg(feature = "dx12")]
pub mod gpu;
#[cfg(feature = "dx12")]
pub mod gpu_driver;
#[cfg(feature = "gpu_native")]
pub mod gpu_native;
#[cfg(feature = "opengl")]
pub mod gpu_opengl;
#[cfg(feature = "vulkan")]
pub mod gpu_vulkan;
#[cfg(feature = "javascript")]
pub mod javascript;
#[cfg(feature = "javascript")]
pub mod javascript_class;
#[cfg(feature = "javascript")]
pub mod javascript_java;
#[cfg(feature = "javascript")]
pub mod javascript_object;
#[cfg(any(feature = "http", feature = "https"))]
mod network;
pub mod platform;
pub mod renderer;
pub mod string;
pub mod types;
pub mod view;

pub use types::*;

/// Catch Rust panics before they can unwind across a foreign ABI boundary.
pub(crate) fn ffi<T: Default>(f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_default()
}

/// # Safety
/// `ptr` must be null or a valid pointer to a UTF-8 string for `len` bytes.
pub(crate) unsafe fn utf8_slice<'a>(ptr: *const core::ffi::c_char, len: usize) -> Option<&'a [u8]> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: The caller guarantees a readable buffer of the supplied length.
    Some(unsafe { std::slice::from_raw_parts(ptr.cast(), len) })
}
