use crate::ffi;
use core::ffi::c_void;

pub struct Buffer {
    pub(crate) bytes: Vec<u8>,
}

pub(crate) fn buffer(bytes: Vec<u8>) -> *mut Buffer {
    Box::into_raw(Box::new(Buffer { bytes }))
}

/// # Safety
/// `data` must be valid for `size` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulCreateBufferFromCopy(data: *const c_void, size: usize) -> *mut Buffer {
    ffi(|| {
        if data.is_null() && size != 0 {
            return std::ptr::null_mut();
        }
        // SAFETY: Guaranteed by the caller for non-null input.
        let bytes = if size == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(data.cast::<u8>(), size) }.to_vec()
        };
        buffer(bytes)
    })
}

/// # Safety
/// `value` must be an owned Buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyBuffer(value: *mut Buffer) {
    if !value.is_null() {
        drop(unsafe { Box::from_raw(value) });
    }
}

/// # Safety
/// `value` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBufferGetData(value: *mut Buffer) -> *mut c_void {
    unsafe { value.as_mut() }.map_or(std::ptr::null_mut(), |v| v.bytes.as_mut_ptr().cast())
}

/// # Safety
/// `value` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBufferGetSize(value: *mut Buffer) -> usize {
    unsafe { value.as_ref() }.map_or(0, |v| v.bytes.len())
}

/// # Safety
/// `value` must be live and uniquely mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulBufferClear(value: *mut Buffer) {
    if let Some(value) = unsafe { value.as_mut() } {
        value.bytes.clear();
    }
}
