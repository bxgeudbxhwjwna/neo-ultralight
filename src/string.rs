//! Owned, UTF-8 `ULString` values with an extra trailing NUL for C callers.
use crate::{ffi, types::ULString, utf8_slice};
use core::ffi::c_char;
use std::ffi::CStr;

pub struct NeoString {
    // Invariant: exactly one trailing zero, not exposed by `len`.
    pub(crate) bytes: Vec<u8>,
}

impl NeoString {
    pub fn new(value: impl AsRef<[u8]>) -> Self {
        let mut bytes = value.as_ref().to_vec();
        if bytes.last() == Some(&0) {
            bytes.pop();
        }
        bytes.push(0);
        Self { bytes }
    }
    pub fn as_str(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(&self.bytes[..self.bytes.len() - 1])
    }
}

pub(crate) fn string(ptr: ULString) -> String {
    // SAFETY: ULString arguments must point to a live NeoString. Null maps to empty.
    unsafe {
        ptr.as_ref()
            .map_or_else(String::new, |value| value.as_str().into_owned())
    }
}

pub(crate) fn owned_string(value: impl AsRef<[u8]>) -> ULString {
    Box::into_raw(Box::new(NeoString::new(value)))
}

/// # Safety
/// `str` must be null or point to a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulCreateString(str: *const c_char) -> ULString {
    ffi(|| {
        if str.is_null() {
            return owned_string("");
        }
        // SAFETY: Guaranteed by this function's contract.
        owned_string(unsafe { CStr::from_ptr(str) }.to_bytes())
    })
}

/// # Safety
/// `str` must be valid for `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulCreateStringUTF8(str: *const c_char, len: usize) -> ULString {
    ffi(|| {
        // SAFETY: Guaranteed by this function's contract.
        unsafe { utf8_slice(str, len) }.map_or_else(std::ptr::null_mut, owned_string)
    })
}

/// # Safety
/// `str` must be valid for `len` UTF-16 code units.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulCreateStringUTF16(str: *const u16, len: usize) -> ULString {
    ffi(|| {
        if str.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: Guaranteed by this function's contract.
        let units = unsafe { std::slice::from_raw_parts(str, len) };
        owned_string(String::from_utf16_lossy(units))
    })
}

/// # Safety
/// `str` must be a live ULString or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulCreateStringFromCopy(str: ULString) -> ULString {
    ffi(|| {
        // SAFETY: Guaranteed by this function's contract.
        unsafe { str.as_ref() }.map_or_else(std::ptr::null_mut, |s| owned_string(&s.bytes))
    })
}

/// # Safety
/// `str` must be an owned string and not used after this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyString(str: ULString) {
    if !str.is_null() {
        // SAFETY: Guaranteed by this function's contract.
        drop(unsafe { Box::from_raw(str) });
    }
}

/// # Safety
/// `str` must be live. The returned pointer is borrowed until mutation/destruction.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulStringGetData(str: ULString) -> *mut c_char {
    // SAFETY: Guaranteed by this function's contract.
    unsafe { str.as_mut() }.map_or(std::ptr::null_mut(), |s| s.bytes.as_mut_ptr().cast())
}

/// # Safety
/// `str` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulStringGetLength(str: ULString) -> usize {
    // SAFETY: Guaranteed by this function's contract.
    unsafe { str.as_ref() }.map_or(0, |s| s.bytes.len() - 1)
}

/// # Safety
/// `str` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulStringIsEmpty(str: ULString) -> bool {
    unsafe { ulStringGetLength(str) == 0 }
}

/// # Safety
/// Both arguments must be live; `dest` must be mutable and owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulStringAssignString(dest: ULString, src: ULString) {
    // SAFETY: Guaranteed by this function's contract; aliasing mutable strings is forbidden.
    if let (Some(dest), Some(src)) = (unsafe { dest.as_mut() }, unsafe { src.as_ref() }) {
        dest.bytes.clone_from(&src.bytes);
    }
}

/// # Safety
/// `dest` must be live; `src` must be NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulStringAssignCString(dest: ULString, src: *const c_char) {
    // SAFETY: Guaranteed by this function's contract.
    if let Some(dest) = unsafe { dest.as_mut() } {
        if src.is_null() {
            dest.bytes = vec![0];
        } else {
            *dest = NeoString::new(unsafe { CStr::from_ptr(src) }.to_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf16_and_embedded_nul_roundtrip() {
        let text: Vec<u16> = "你好 🦀".encode_utf16().collect();
        let value = unsafe { ulCreateStringUTF16(text.as_ptr(), text.len()) };
        let result = unsafe { CStr::from_ptr(ulStringGetData(value)) }
            .to_str()
            .unwrap();
        assert_eq!(result, "你好 🦀");
        assert_eq!(unsafe { ulStringGetLength(value) }, result.len());
        unsafe { ulDestroyString(value) };
        let raw = b"a\0b";
        let value = owned_string(raw);
        assert_eq!(unsafe { ulStringGetLength(value) }, 3);
        unsafe { ulDestroyString(value) };
    }
}
