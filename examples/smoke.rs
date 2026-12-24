//! Minimal offline smoke: HTML + CSS rendering, QuickJS, and PNG output.
//!
//! Run from the repository root with `cargo run --example smoke`.

use std::error::Error;
use std::ffi::{CStr, CString};
use std::path::PathBuf;
use std::ptr;

use neo_ultralight::bitmap::{
    ulBitmapEncodePNG, ulBitmapGetHeight, ulBitmapGetRowBytes, ulBitmapGetWidth,
    ulBitmapLockPixels, ulBitmapSurfaceGetBitmap, ulBitmapUnlockPixels,
};
use neo_ultralight::buffer::{ulBufferGetData, ulBufferGetSize, ulDestroyBuffer};
use neo_ultralight::config::{
    ulCreateConfig, ulCreateViewConfig, ulDestroyConfig, ulDestroyViewConfig,
};
use neo_ultralight::string::{ulCreateString, ulDestroyString, ulStringGetData};
use neo_ultralight::types::{ULBitmap, ULRenderer, ULString, ULView};
use neo_ultralight::view::{
    ulCreateRenderer, ulCreateView, ulDestroyRenderer, ulRender, ulUpdate, ulViewEvaluateScript,
    ulViewGetSurface, ulViewGetTitle, ulViewLoadHTML,
};

struct OwnedString(ULString);

impl OwnedString {
    fn new(value: &CStr) -> Self {
        // SAFETY: value is NUL-terminated; the C API copies its contents.
        Self(unsafe { ulCreateString(value.as_ptr()) })
    }
}

impl Drop for OwnedString {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns the string and releases it exactly once.
        unsafe { ulDestroyString(self.0) };
    }
}

struct OwnedRenderer(ULRenderer);

impl Drop for OwnedRenderer {
    fn drop(&mut self) {
        // SAFETY: the Renderer also releases its child View and Surface.
        unsafe { ulDestroyRenderer(self.0) };
    }
}

/// Copy a borrowed string before another getter can replace its storage.
///
/// # Safety
/// `value` must be null or a live string owned by its parent object.
unsafe fn copy_string(value: ULString) -> Result<String, Box<dyn Error>> {
    if value.is_null() {
        return Err("the runtime returned a null string".into());
    }
    // SAFETY: the caller guarantees a live string and the getter returns UTF-8
    // with a trailing NUL; copying it does not transfer ownership.
    let data = unsafe { ulStringGetData(value) };
    if data.is_null() {
        return Err("the runtime returned null string data".into());
    }
    // SAFETY: data points to the live string's NUL-terminated storage.
    Ok(unsafe { CStr::from_ptr(data) }.to_str()?.to_owned())
}

/// Read one pixel without keeping a pointer into the bitmap across FFI calls.
///
/// # Safety
/// `bitmap` must be live and have a packed four-byte BGRA row at `(x, y)`.
unsafe fn pixel_bgra(bitmap: ULBitmap, x: u32, y: u32) -> [u8; 4] {
    // SAFETY: guaranteed by the caller; the View remains alive and unresized.
    let width = unsafe { ulBitmapGetWidth(bitmap) };
    let height = unsafe { ulBitmapGetHeight(bitmap) };
    assert!(x < width && y < height);
    let row_bytes = unsafe { ulBitmapGetRowBytes(bitmap) };
    let pixels = unsafe { ulBitmapLockPixels(bitmap) }.cast::<u8>();
    assert!(!pixels.is_null());
    let offset = y as usize * row_bytes as usize + x as usize * 4;
    // SAFETY: the checked coordinate is within the allocated bitmap storage.
    let pixel = unsafe { std::slice::from_raw_parts(pixels.add(offset), 4) }
        .try_into()
        .unwrap();
    unsafe { ulBitmapUnlockPixels(bitmap) };
    pixel
}

fn main() -> Result<(), Box<dyn Error>> {
    // SAFETY: each owned handle is released by its matching destructor; the
    // View and its borrowed Surface/Bitmap remain owned by the Renderer.
    let renderer = unsafe {
        let config = ulCreateConfig();
        if config.is_null() {
            return Err("ulCreateConfig failed".into());
        }
        let renderer = ulCreateRenderer(config);
        ulDestroyConfig(config);
        if renderer.is_null() {
            return Err("ulCreateRenderer failed".into());
        }
        OwnedRenderer(renderer)
    };

    // SAFETY: renderer is alive and the view configuration is only borrowed
    // for this call. Null session selects the renderer's default session.
    let view: ULView = unsafe {
        let config = ulCreateViewConfig();
        let view = ulCreateView(renderer.0, 480, 270, config, ptr::null_mut());
        ulDestroyViewConfig(config);
        view
    };
    if view.is_null() {
        return Err("ulCreateView failed".into());
    }

    let html = CString::new(
        r#"<!doctype html>
<html><head><title>neo-ultralight smoke</title><style>
html, body { margin: 0; width: 100%; height: 100%; background: #204060; }
body { color: white; font-family: sans-serif; }
h1 { margin: 24px; font-size: 28px; }
p { margin: 24px; }
</style></head><body>
<h1>neo-ultralight is running</h1>
<p>HTML + CSS rendered on CPU; JavaScript executed by QuickJS.</p>
</body></html>"#,
    )?;
    let html = OwnedString::new(&html);
    // SAFETY: view and html are live; the document is synchronously loaded.
    unsafe { ulViewLoadHTML(view, html.0) };
    // SAFETY: renderer is live; one update/render cycle produces the bitmap.
    unsafe {
        ulUpdate(renderer.0);
        ulRender(renderer.0);
    }

    let script = CString::new("6 * 7")?;
    let script = OwnedString::new(&script);
    let mut exception = ptr::null_mut();
    // SAFETY: view/script are live and exception points to writable storage.
    // Both returned strings are borrowed from the View and copied immediately.
    let evaluation = unsafe {
        let result = ulViewEvaluateScript(view, script.0, &mut exception);
        let error = copy_string(exception)?;
        if !error.is_empty() {
            return Err(format!("JavaScript failed: {error}").into());
        }
        copy_string(result)?
    };
    // SAFETY: view is live; the returned title is copied before further calls.
    let title = unsafe { copy_string(ulViewGetTitle(view))? };
    assert_eq!(evaluation, "42");
    assert_eq!(title, "neo-ultralight smoke");

    // SAFETY: the software View owns these borrowed handles for its lifetime.
    let (bitmap, pixel) = unsafe {
        let surface = ulViewGetSurface(view);
        if surface.is_null() {
            return Err("the software View has no bitmap Surface".into());
        }
        let bitmap = ulBitmapSurfaceGetBitmap(surface);
        if bitmap.is_null() {
            return Err("the bitmap Surface has no pixels".into());
        }
        (bitmap, pixel_bgra(bitmap, 2, 2))
    };
    assert_eq!(pixel, [96, 64, 32, 255], "unexpected BGRA background");

    // SAFETY: bitmap is live; the returned PNG buffer is owned by this scope.
    let png = unsafe {
        let buffer = ulBitmapEncodePNG(bitmap);
        if buffer.is_null() {
            return Err("ulBitmapEncodePNG failed".into());
        }
        let size = ulBufferGetSize(buffer);
        let data = ulBufferGetData(buffer).cast::<u8>();
        let bytes = std::slice::from_raw_parts(data, size).to_vec();
        ulDestroyBuffer(buffer);
        bytes
    };
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

    let output = std::env::args_os().nth(1).map_or_else(
        || PathBuf::from("target/neo-ultralight-smoke.png"),
        PathBuf::from,
    );
    if let Some(parent) = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&output, png)?;
    println!("PASS: title={title:?}, JavaScript={evaluation}, BGRA(2,2)={pixel:?}");
    println!("Rendered PNG: {}", output.display());
    Ok(())
}
