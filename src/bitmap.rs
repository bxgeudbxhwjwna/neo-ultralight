//! Owned bitmap pixels and the default dirty-tracking bitmap surface.
use crate::{buffer::buffer, ffi, types::*};
use core::ffi::{c_char, c_void};
use std::ffi::CStr;
use std::sync::Mutex;

#[derive(Clone, Copy)]
struct FormatInfo {
    block_width: u32,
    block_height: u32,
    block_bytes: u32,
}
#[repr(C)]
pub struct ULBitmapFormatInfo {
    pub block_width: u32,
    pub block_height: u32,
    pub block_bytes: u32,
}
fn info(format: ULBitmapFormat) -> FormatInfo {
    let (block_width, block_height, block_bytes) = match format {
        ULBitmapFormat::A8Unorm => (1, 1, 1),
        ULBitmapFormat::Bgra8UnormSrgb => (1, 1, 4),
        ULBitmapFormat::Rg8Unorm => (1, 1, 2),
        ULBitmapFormat::Bc1Unorm => (4, 4, 8),
        ULBitmapFormat::Bc2Unorm | ULBitmapFormat::Bc3Unorm | ULBitmapFormat::Bc7Unorm => {
            (4, 4, 16)
        }
        ULBitmapFormat::Rgba16f | ULBitmapFormat::Rgba16ui => (1, 1, 8),
        ULBitmapFormat::Rgba32f => (1, 1, 16),
    };
    FormatInfo {
        block_width,
        block_height,
        block_bytes,
    }
}
fn compressed(format: ULBitmapFormat) -> bool {
    info(format).block_width != 1
}
fn checked_size(
    width: u32,
    height: u32,
    format: ULBitmapFormat,
    alignment: u32,
) -> Option<(u32, usize)> {
    if width == 0
        || height == 0
        || width > UL_BITMAP_MAX_DIMENSION
        || height > UL_BITMAP_MAX_DIMENSION
    {
        return None;
    }
    let f = info(format);
    let row = width.div_ceil(f.block_width).checked_mul(f.block_bytes)?;
    let row_bytes = if alignment <= 1 {
        row
    } else {
        row.checked_add(alignment - 1)? / alignment * alignment
    };
    let size = (row_bytes as usize).checked_mul(height.div_ceil(f.block_height) as usize)?;
    // Refuse unreasonable single allocations even below the format's geometric maximum.
    if size > 2 * 1024 * 1024 * 1024usize {
        return None;
    }
    Some((row_bytes, size))
}

pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub format: ULBitmapFormat,
    pub row_bytes: u32,
    pub size: usize,
    pub owns_pixels: bool,
    pub(crate) destroyable: bool,
    pixels: Vec<u8>,
    pub lock: Mutex<()>,
}
impl Bitmap {
    fn new(width: u32, height: u32, format: ULBitmapFormat, alignment: u32) -> Option<Self> {
        let (row_bytes, size) = checked_size(width, height, format, alignment)?;
        Some(Self {
            width,
            height,
            format,
            row_bytes,
            size,
            owns_pixels: true,
            destroyable: false,
            pixels: vec![0; size],
            lock: Mutex::new(()),
        })
    }
    fn empty() -> Self {
        Self {
            width: 0,
            height: 0,
            format: ULBitmapFormat::Bgra8UnormSrgb,
            row_bytes: 0,
            size: 0,
            owns_pixels: true,
            destroyable: false,
            pixels: Vec::new(),
            lock: Mutex::new(()),
        }
    }
    fn copy_of(other: &Self) -> Self {
        Self {
            width: other.width,
            height: other.height,
            format: other.format,
            row_bytes: other.row_bytes,
            size: other.size,
            owns_pixels: other.owns_pixels,
            destroyable: false,
            pixels: other.pixels.clone(),
            lock: Mutex::new(()),
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ulGetBitmapFormatInfo(format: ULBitmapFormat) -> ULBitmapFormatInfo {
    let f = info(format);
    ULBitmapFormatInfo {
        block_width: f.block_width,
        block_height: f.block_height,
        block_bytes: f.block_bytes,
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn ulIsCompressedFormat(format: ULBitmapFormat) -> bool {
    compressed(format)
}
#[unsafe(no_mangle)]
pub extern "C" fn ulCreateEmptyBitmap() -> ULBitmap {
    owned(Bitmap::empty())
}
fn owned(mut bitmap: Bitmap) -> ULBitmap {
    bitmap.destroyable = true;
    Box::into_raw(Box::new(bitmap))
}
#[unsafe(no_mangle)]
pub extern "C" fn ulCreateBitmap(width: u32, height: u32, format: ULBitmapFormat) -> ULBitmap {
    ulCreateBitmapAligned(width, height, format, 1)
}
#[unsafe(no_mangle)]
pub extern "C" fn ulCreateBitmapAligned(
    width: u32,
    height: u32,
    format: ULBitmapFormat,
    alignment: u32,
) -> ULBitmap {
    ffi(|| Bitmap::new(width, height, format, alignment).map_or(std::ptr::null_mut(), owned))
}
/// # Safety
/// `pixels` must be readable for `size` bytes. Non-owning buffers are not supported by this backend.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulCreateBitmapFromPixels(
    width: u32,
    height: u32,
    format: ULBitmapFormat,
    row_bytes: u32,
    pixels: *const c_void,
    size: usize,
    should_copy: bool,
) -> ULBitmap {
    if pixels.is_null() || size == 0 || !should_copy {
        return std::ptr::null_mut();
    }
    let Some((required_row, _)) = checked_size(width, height, format, 1) else {
        return std::ptr::null_mut();
    };
    let Some((padded_row, padded_size)) = checked_size(width, height, format, row_bytes) else {
        return std::ptr::null_mut();
    };
    // The last row need not include alignment padding. Never read padding that
    // is not part of the caller's `size`-byte allocation.
    let required_size = (padded_size - row_bytes as usize)
        .checked_add(required_row as usize)
        .expect("validated bitmap size");
    if row_bytes < required_row || row_bytes != padded_row || size < required_size {
        return std::ptr::null_mut();
    }
    // SAFETY: Caller guarantees `size` readable bytes; the destination owns
    // padding beyond the source's last row and we leave it zero initialized.
    let source = unsafe { std::slice::from_raw_parts(pixels.cast::<u8>(), required_size) };
    let mut bitmap = Bitmap::new(width, height, format, row_bytes).unwrap();
    let rows = height.div_ceil(info(format).block_height) as usize;
    for row in 0..rows {
        let offset = row * row_bytes as usize;
        let length = if row + 1 == rows {
            required_row as usize
        } else {
            row_bytes as usize
        };
        bitmap.pixels[offset..offset + length].copy_from_slice(&source[offset..offset + length]);
    }
    owned(bitmap)
}
/// # Safety
/// `existing_bitmap` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulCreateBitmapFromCopy(existing_bitmap: ULBitmap) -> ULBitmap {
    unsafe { existing_bitmap.as_ref() }.map_or(std::ptr::null_mut(), |b| owned(Bitmap::copy_of(b)))
}
/// # Safety
/// `bitmap` must be an owned bitmap; surface-owned borrowed bitmaps must not be destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyBitmap(bitmap: ULBitmap) {
    if !bitmap.is_null() {
        // A null lock marker denotes an internally-owned bitmap, not a raw Box allocation.
        if unsafe { (*bitmap).destroyable } {
            drop(unsafe { Box::from_raw(bitmap) });
        }
    }
}
macro_rules! getters { ($($name:ident -> $ty:ty => $field:ident),* $(,)?) => {$ (
    /// # Safety
    /// `bitmap` must be live.
    #[unsafe(no_mangle)] pub unsafe extern "C" fn $name(bitmap: ULBitmap) -> $ty {
        unsafe { bitmap.as_ref() }.map_or_default(|b| b.$field)
    }
)* }; }
getters! {
    ulBitmapGetWidth -> u32 => width, ulBitmapGetHeight -> u32 => height,
     ulBitmapGetRowBytes -> u32 => row_bytes,
    ulBitmapGetSize -> usize => size, ulBitmapOwnsPixels -> bool => owns_pixels,
}
/// # Safety
/// `bitmap` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapGetBpp(bitmap: ULBitmap) -> u32 {
    unsafe { bitmap.as_ref() }.map_or(0, |b| info(b.format).block_bytes)
}
/// # Safety
/// `bitmap` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapGetFormat(bitmap: ULBitmap) -> ULBitmapFormat {
    unsafe { bitmap.as_ref() }.map_or(ULBitmapFormat::Bgra8UnormSrgb, |b| b.format)
}
/// # Safety
/// `bitmap` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapGetBounds(bitmap: ULBitmap) -> ULIntRect {
    unsafe { bitmap.as_ref() }.map_or_else(ULIntRect::empty, |b| ULIntRect {
        left: 0,
        top: 0,
        right: b.width as i32,
        bottom: b.height as i32,
    })
}
/// # Safety
/// `bitmap` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapIsCompressed(bitmap: ULBitmap) -> bool {
    unsafe { bitmap.as_ref() }.is_some_and(|b| compressed(b.format))
}
#[unsafe(no_mangle)]
pub extern "C" fn ulBitmapMaxDimension() -> u32 {
    UL_BITMAP_MAX_DIMENSION
}
/// # Safety
/// `bitmap` must be live and not currently resized or destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapLockPixels(bitmap: ULBitmap) -> *mut c_void {
    unsafe { bitmap.as_mut() }.map_or(std::ptr::null_mut(), |b| b.pixels.as_mut_ptr().cast())
}
/// # Safety
/// `bitmap` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapUnlockPixels(_bitmap: ULBitmap) {}
/// # Safety
/// `bitmap` must be live and locked.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapRawPixels(bitmap: ULBitmap) -> *mut c_void {
    unsafe { ulBitmapLockPixels(bitmap) }
}
/// # Safety
/// `bitmap` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapIsEmpty(bitmap: ULBitmap) -> bool {
    unsafe { bitmap.as_ref() }.is_none_or(|b| b.width == 0 || b.height == 0 || b.pixels.is_empty())
}
/// # Safety
/// `bitmap` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapErase(bitmap: ULBitmap) {
    if let Some(b) = unsafe { bitmap.as_mut() } {
        b.pixels.fill(0);
    }
}
/// # Safety
/// `bitmap` and `source` must be live, with no mutable aliasing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapSet(bitmap: ULBitmap, source: ULBitmap) {
    if let (Some(dest), Some(src)) = (unsafe { bitmap.as_mut() }, unsafe { source.as_ref() }) {
        let replacement = Bitmap::copy_of(src);
        dest.width = replacement.width;
        dest.height = replacement.height;
        dest.format = replacement.format;
        dest.row_bytes = replacement.row_bytes;
        dest.size = replacement.size;
        dest.pixels = replacement.pixels;
        dest.owns_pixels = replacement.owns_pixels;
    }
}
/// # Safety
/// `bitmap` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapSwapRedBlueChannels(bitmap: ULBitmap) {
    if let Some(b) =
        unsafe { bitmap.as_mut() }.filter(|b| b.format == ULBitmapFormat::Bgra8UnormSrgb)
    {
        for y in 0..b.height {
            for x in 0..b.width {
                let i = y as usize * b.row_bytes as usize + x as usize * 4;
                b.pixels.swap(i, i + 2);
            }
        }
    }
}
/// # Safety
/// `bitmap` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapConvertToStraightAlpha(bitmap: ULBitmap) {
    if let Some(b) =
        unsafe { bitmap.as_mut() }.filter(|b| b.format == ULBitmapFormat::Bgra8UnormSrgb)
    {
        for y in 0..b.height {
            for x in 0..b.width {
                let i = y as usize * b.row_bytes as usize + x as usize * 4;
                let a = b.pixels[i + 3] as u32;
                if a != 0 && a != 255 {
                    for c in 0..3 {
                        b.pixels[i + c] = (b.pixels[i + c] as u32 * 255 / a).min(255) as u8;
                    }
                }
            }
        }
    }
}
/// # Safety
/// `bitmap` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapConvertToPremultipliedAlpha(bitmap: ULBitmap) {
    if let Some(b) =
        unsafe { bitmap.as_mut() }.filter(|b| b.format == ULBitmapFormat::Bgra8UnormSrgb)
    {
        for y in 0..b.height {
            for x in 0..b.width {
                let i = y as usize * b.row_bytes as usize + x as usize * 4;
                let a = b.pixels[i + 3] as u32;
                for c in 0..3 {
                    b.pixels[i + c] = ((b.pixels[i + c] as u32 * a + 127) / 255) as u8;
                }
            }
        }
    }
}
/// # Safety
/// Bitmaps must be live; source and destination must not alias.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapResample(
    bitmap: ULBitmap,
    destination: ULBitmap,
    high_quality: bool,
) -> bool {
    let (Some(src), Some(dst)) = (unsafe { bitmap.as_ref() }, unsafe { destination.as_mut() })
    else {
        return false;
    };
    if src.format != ULBitmapFormat::Bgra8UnormSrgb
        || dst.format != ULBitmapFormat::Bgra8UnormSrgb
        || src.width == 0
        || dst.width == 0
    {
        return false;
    }
    for y in 0..dst.height {
        for x in 0..dst.width {
            let sx = (x as f32 + 0.5) * src.width as f32 / dst.width as f32 - 0.5;
            let sy = (y as f32 + 0.5) * src.height as f32 / dst.height as f32 - 0.5;
            let di = y as usize * dst.row_bytes as usize + x as usize * 4;
            if !high_quality {
                let si = sy.round().clamp(0.0, (src.height - 1) as f32) as usize
                    * src.row_bytes as usize
                    + sx.round().clamp(0.0, (src.width - 1) as f32) as usize * 4;
                dst.pixels[di..di + 4].copy_from_slice(&src.pixels[si..si + 4]);
            } else {
                let x0 = sx.floor() as i32;
                let y0 = sy.floor() as i32;
                let fx = sx - x0 as f32;
                let fy = sy - y0 as f32;
                for c in 0..4 {
                    let mut sum = 0.0;
                    for (xx, yy, wx, wy) in [
                        (x0, y0, 1.0 - fx, 1.0 - fy),
                        (x0 + 1, y0, fx, 1.0 - fy),
                        (x0, y0 + 1, 1.0 - fx, fy),
                        (x0 + 1, y0 + 1, fx, fy),
                    ] {
                        let xx = xx.clamp(0, src.width as i32 - 1) as usize;
                        let yy = yy.clamp(0, src.height as i32 - 1) as usize;
                        sum +=
                            src.pixels[yy * src.row_bytes as usize + xx * 4 + c] as f32 * wx * wy;
                    }
                    dst.pixels[di + c] = sum.round() as u8;
                }
            }
        }
    }
    true
}
/// # Safety
/// Bitmaps must be live; source and destination must not alias.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapDrawBitmap(
    bitmap: ULBitmap,
    src_rect: ULIntRect,
    dest_rect: ULIntRect,
    src: ULBitmap,
    _pad_repeat: bool,
) -> bool {
    if src_rect.is_empty()
        || dest_rect.is_empty()
        || src_rect.left < 0
        || src_rect.top < 0
        || dest_rect.left < 0
        || dest_rect.top < 0
    {
        return false;
    }
    let (Some(dst), Some(src)) = (unsafe { bitmap.as_mut() }, unsafe { src.as_ref() }) else {
        return false;
    };
    if src.format != ULBitmapFormat::Bgra8UnormSrgb || dst.format != ULBitmapFormat::Bgra8UnormSrgb
    {
        return false;
    }
    if src_rect.right > src.width as i32
        || src_rect.bottom > src.height as i32
        || dest_rect.right > dst.width as i32
        || dest_rect.bottom > dst.height as i32
    {
        return false;
    }
    let sw = src_rect.right - src_rect.left;
    let sh = src_rect.bottom - src_rect.top;
    for y in 0..(dest_rect.bottom - dest_rect.top) {
        for x in 0..(dest_rect.right - dest_rect.left) {
            let xx = src_rect.left + x * sw / (dest_rect.right - dest_rect.left);
            let yy = src_rect.top + y * sh / (dest_rect.bottom - dest_rect.top);
            let si = yy as usize * src.row_bytes as usize + xx as usize * 4;
            let di = (dest_rect.top + y) as usize * dst.row_bytes as usize
                + (dest_rect.left + x) as usize * 4;
            dst.pixels[di..di + 4].copy_from_slice(&src.pixels[si..si + 4]);
        }
    }
    true
}

pub struct BitmapSurface {
    pub bitmap: Box<Bitmap>,
    pub dirty: Mutex<Vec<ULIntRect>>,
    pub(crate) owner: ULView,
}
impl BitmapSurface {
    pub fn new(width: u32, height: u32, alignment: u32) -> Option<Self> {
        Some(Self {
            bitmap: Box::new(Bitmap::new(
                width,
                height,
                ULBitmapFormat::Bgra8UnormSrgb,
                alignment,
            )?),
            dirty: Mutex::new(Vec::new()),
            owner: std::ptr::null_mut(),
        })
    }
    /// Own the upload bytes before any external GPUDriver callback can resize
    /// the View and replace this surface's allocation.
    pub(crate) fn copy_pixels(&self) -> Vec<u8> {
        self.bitmap.pixels.clone()
    }

    pub(crate) fn replace_pixels(&mut self, pixels: &[u8]) {
        for y in 0..self.bitmap.height as usize {
            let start = y * self.bitmap.row_bytes as usize;
            let len = self.bitmap.width as usize * 4;
            self.bitmap.pixels[start..start + len].copy_from_slice(&pixels[y * len..(y + 1) * len]);
        }
        self.mark_dirty(ULIntRect {
            left: 0,
            top: 0,
            right: self.bitmap.width as i32,
            bottom: self.bitmap.height as i32,
        });
    }
    pub(crate) fn mark_dirty(&self, rect: ULIntRect) {
        if let Ok(mut dirty) = self.dirty.lock() {
            dirty.push(rect);
        }
    }
}
macro_rules! surface_getters { ($($name:ident -> $ty:ty => $field:ident),* $(,)?) => {$ (
    /// # Safety
    /// `surface` must be live.
    #[unsafe(no_mangle)] pub unsafe extern "C" fn $name(surface: ULSurface) -> $ty {
        unsafe { surface.as_ref() }.map_or_default(|s| s.bitmap.$field)
    }
)* }; }
surface_getters! { ulSurfaceGetWidth -> u32 => width, ulSurfaceGetHeight -> u32 => height, ulSurfaceGetRowBytes -> u32 => row_bytes, ulSurfaceGetSize -> usize => size }
/// # Safety
/// `surface` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceLockPixels(surface: ULSurface) -> *mut c_void {
    unsafe { surface.as_mut() }.map_or(std::ptr::null_mut(), |s| {
        s.bitmap.pixels.as_mut_ptr().cast()
    })
}
/// # Safety
/// `surface` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceUnlockPixels(_surface: ULSurface) {}
/// # Safety
/// `surface` must be live and not locked.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceResize(surface: ULSurface, width: u32, height: u32) {
    if let Some(s) = unsafe { surface.as_mut() } {
        if !s.owner.is_null() {
            // SAFETY: A View owns its Surface for its entire lifetime. Route
            // resizing through the owner so rendering cannot target a bitmap
            // with dimensions different from the View.
            unsafe { crate::view::ulViewResize(s.owner, width, height) };
        } else if let Some(new) = Bitmap::new(width, height, ULBitmapFormat::Bgra8UnormSrgb, 1) {
            s.bitmap = Box::new(new);
        }
    }
}
/// # Safety
/// `surface` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceSetDirtyBounds(surface: ULSurface, bounds: ULIntRect) {
    if let Some(s) = unsafe { surface.as_ref() } {
        s.mark_dirty(bounds);
    }
}
/// # Safety
/// `surface` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceGetDirtyBounds(surface: ULSurface) -> ULIntRect {
    unsafe { surface.as_ref() }
        .and_then(|s| {
            s.dirty
                .lock()
                .ok()
                .map(|d| d.iter().fold(ULIntRect::empty(), |a, b| a.union(*b)))
        })
        .unwrap_or_else(ULIntRect::empty)
}
/// # Safety
/// `surface` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceClearDirtyBounds(surface: ULSurface) {
    if let Some(s) = unsafe { surface.as_ref() } {
        if let Ok(mut d) = s.dirty.lock() {
            d.clear();
        }
    }
}
/// # Safety
/// `surface` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceScroll(
    _surface: ULSurface,
    _rect: ULIntRect,
    _dx: i32,
    _dy: i32,
) -> bool {
    false
}
/// # Safety
/// `pixels` must point to a valid buffer with the described row stride.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceShiftPixels(
    pixels: *mut c_void,
    row_bytes: u32,
    rect: ULIntRect,
    dx: i32,
    dy: i32,
) {
    if pixels.is_null() || rect.is_empty() || row_bytes == 0 {
        return;
    }
    let width = (rect.right - rect.left) as usize;
    let bytes = width * 4;
    for y in 0..(rect.bottom - rect.top) {
        let sy = if dy >= 0 {
            rect.bottom - 1 - y
        } else {
            rect.top + y
        };
        // SAFETY: Caller supplies the whole valid pixel buffer and rectangle.
        unsafe {
            std::ptr::copy(
                pixels
                    .cast::<u8>()
                    .add(sy as usize * row_bytes as usize + rect.left as usize * 4),
                pixels
                    .cast::<u8>()
                    .add((sy + dy) as usize * row_bytes as usize + (rect.left + dx) as usize * 4),
                bytes,
            );
        }
    }
}
/// # Safety
/// `surface` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceGetDirtyRectCount(surface: ULSurface) -> u32 {
    unsafe { surface.as_ref() }
        .and_then(|s| s.dirty.lock().ok().map(|d| d.len() as u32))
        .unwrap_or(0)
}
/// # Safety
/// `surface` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceGetDirtyRect(surface: ULSurface, index: u32) -> ULIntRect {
    unsafe { surface.as_ref() }
        .and_then(|s| {
            s.dirty
                .lock()
                .ok()
                .and_then(|d| d.get(index as usize).copied())
        })
        .unwrap_or_else(ULIntRect::empty)
}
/// # Safety
/// `surface` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSurfaceGetUserData(_surface: ULSurface) -> *mut c_void {
    std::ptr::null_mut()
}
/// # Safety
/// `surface` must be live; returned bitmap is borrowed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapSurfaceGetBitmap(surface: ULBitmapSurface) -> ULBitmap {
    unsafe { surface.as_mut() }.map_or(std::ptr::null_mut(), |s| &mut *s.bitmap)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}
fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in bytes {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}
fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(data);
    let mut crc_data = name.to_vec();
    crc_data.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
}
/// # Safety
/// `bitmap` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapEncodePNGEx(
    bitmap: ULBitmap,
    convert_to_rgba: bool,
    convert_to_straight_alpha: bool,
) -> ULBuffer {
    let Some(b) = (unsafe { bitmap.as_ref() })
        .filter(|b| b.format == ULBitmapFormat::Bgra8UnormSrgb && b.width > 0)
    else {
        return std::ptr::null_mut();
    };
    let mut raw = Vec::with_capacity((b.width as usize * 4 + 1) * b.height as usize);
    for y in 0..b.height as usize {
        raw.push(0);
        for x in 0..b.width as usize {
            let i = y * b.row_bytes as usize + x * 4;
            let mut px = [
                b.pixels[i],
                b.pixels[i + 1],
                b.pixels[i + 2],
                b.pixels[i + 3],
            ];
            if convert_to_straight_alpha && px[3] != 0 && px[3] != 255 {
                for c in 0..3 {
                    px[c] = (px[c] as u32 * 255 / px[3] as u32).min(255) as u8;
                }
            }
            if convert_to_rgba {
                px.swap(0, 2);
            }
            raw.extend_from_slice(&px);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut offset = 0;
    while offset < raw.len() {
        let len = (raw.len() - offset).min(65535);
        z.push(if offset + len == raw.len() { 1 } else { 0 });
        z.extend_from_slice(&(len as u16).to_le_bytes());
        z.extend_from_slice(&(!(len as u16)).to_le_bytes());
        z.extend_from_slice(&raw[offset..offset + len]);
        offset += len;
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&b.width.to_be_bytes());
    ihdr.extend_from_slice(&b.height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &z);
    chunk(&mut png, b"IEND", &[]);
    buffer(png)
}
/// # Safety
/// `bitmap` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapEncodePNG(bitmap: ULBitmap) -> ULBuffer {
    unsafe { ulBitmapEncodePNGEx(bitmap, true, true) }
}
/// # Safety
/// `bitmap` must be live; `path` must be a NUL-terminated path.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapWritePNGEx(
    bitmap: ULBitmap,
    path: *const c_char,
    convert_to_rgba: bool,
    convert_to_straight_alpha: bool,
) -> bool {
    if path.is_null() {
        return false;
    }
    let encoded =
        unsafe { ulBitmapEncodePNGEx(bitmap, convert_to_rgba, convert_to_straight_alpha) };
    if encoded.is_null() {
        return false;
    }
    // SAFETY: Buffer is newly owned and path is guaranteed by caller.
    unsafe {
        let result = std::fs::write(
            CStr::from_ptr(path).to_string_lossy().as_ref(),
            &(*encoded).bytes,
        )
        .is_ok();
        crate::buffer::ulDestroyBuffer(encoded);
        result
    }
}
/// # Safety
/// `bitmap` must be live; `path` must be a NUL-terminated path.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBitmapWritePNG(bitmap: ULBitmap, path: *const c_char) -> bool {
    unsafe { ulBitmapWritePNGEx(bitmap, path, true, true) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aligned_pixels_resample_and_dirty_rect() {
        let b = ulCreateBitmapAligned(2, 2, ULBitmapFormat::Bgra8UnormSrgb, 16);
        assert_eq!(unsafe { ulBitmapGetRowBytes(b) }, 16);
        unsafe {
            ulBitmapErase(b);
            let p = ulBitmapLockPixels(b).cast::<u8>();
            *p = 10;
            *p.add(1) = 20;
            *p.add(2) = 30;
            *p.add(3) = 255;
        }
        let d = ulCreateBitmap(4, 4, ULBitmapFormat::Bgra8UnormSrgb);
        assert!(unsafe { ulBitmapResample(b, d, true) });
        let mut s = BitmapSurface::new(2, 2, 16).unwrap();
        s.mark_dirty(ULIntRect {
            left: 0,
            top: 0,
            right: 2,
            bottom: 1,
        });
        assert_eq!(unsafe { ulSurfaceGetDirtyRectCount(&mut s) }, 1);
        let borrowed = unsafe { ulBitmapSurfaceGetBitmap(&mut s) };
        unsafe { ulDestroyBitmap(borrowed) };
        assert_eq!(unsafe { ulBitmapGetWidth(borrowed) }, 2);
        unsafe {
            ulDestroyBitmap(b);
            ulDestroyBitmap(d);
        }
    }
    #[test]
    fn empty_bitmap_and_png() {
        let empty = ulCreateEmptyBitmap();
        assert!(unsafe { ulBitmapIsEmpty(empty) });
        unsafe { ulDestroyBitmap(empty) };
        let bitmap = ulCreateBitmap(1, 1, ULBitmapFormat::Bgra8UnormSrgb);
        let png = unsafe { ulBitmapEncodePNG(bitmap) };
        assert!(unsafe { crate::buffer::ulBufferGetSize(png) } > 50);
        unsafe {
            crate::buffer::ulDestroyBuffer(png);
            ulDestroyBitmap(bitmap);
        }
    }
    #[test]
    fn invalid_dimensions_are_rejected() {
        assert!(ulCreateBitmap(u32::MAX, 2, ULBitmapFormat::Bgra8UnormSrgb).is_null());
        assert_eq!(crc32(b"123456789"), 0xcbf43926);
    }
}
