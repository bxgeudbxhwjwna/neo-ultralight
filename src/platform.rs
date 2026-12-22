//! Process-wide embedder hooks. Renderer reads these before creating views.
use crate::types::{ULLogLevel, ULString};
use core::ffi::c_void;
use std::sync::RwLock;

pub type ULLoggerLogMessageCallback = unsafe extern "C" fn(*mut c_void, ULLogLevel, ULString);
#[derive(Clone, Copy)]
pub(crate) struct Logger {
    pub callback: Option<ULLoggerLogMessageCallback>,
    pub user_data: *mut c_void,
}
// The embedder owns synchronization of callbacks, matching Ultralight's platform contract.
unsafe impl Send for Logger {}
unsafe impl Sync for Logger {}
static LOGGER: RwLock<Logger> = RwLock::new(Logger {
    callback: None,
    user_data: std::ptr::null_mut(),
});

pub(crate) fn log(level: ULLogLevel, message: &str) {
    let logger = LOGGER.read().map(|v| *v).unwrap_or(Logger {
        callback: None,
        user_data: std::ptr::null_mut(),
    });
    if let Some(callback) = logger.callback {
        let message = crate::string::owned_string(message);
        // SAFETY: Callback and user_data were registered as a pair by the embedder.
        unsafe {
            callback(logger.user_data, level, message);
            crate::string::ulDestroyString(message);
        }
    }
}

/// # Safety
/// `user_data` must remain valid until replaced; callback must obey C ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulPlatformSetLogger(
    callback: Option<ULLoggerLogMessageCallback>,
    user_data: *mut c_void,
) {
    if let Ok(mut logger) = LOGGER.write() {
        *logger = Logger {
            callback,
            user_data,
        };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ulPlatformUsePlatformFontLoader() {}
#[unsafe(no_mangle)]
pub extern "C" fn ulPlatformUseDefaultFontLoader() {}
