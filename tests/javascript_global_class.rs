#![cfg(feature = "javascript")]

use core::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use neo_ultralight::javascript::*;
use neo_ultralight::javascript_class::*;
use neo_ultralight::javascript_java::*;
use neo_ultralight::javascript_object::*;

static INITIALIZATIONS: AtomicUsize = AtomicUsize::new(0);
static FINALIZATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn initialize(_: JSContextRef, global: JSObjectRef) {
    assert_eq!(
        unsafe { JSObjectGetPrivate(global) },
        0x1234usize as *mut c_void
    );
    INITIALIZATIONS.fetch_add(1, Ordering::Relaxed);
}

unsafe extern "C" fn finalize(global: JSObjectRef) {
    assert_eq!(
        unsafe { JSObjectGetPrivate(global) },
        0x1234usize as *mut c_void
    );
    FINALIZATIONS.fetch_add(1, Ordering::Relaxed);
}

unsafe extern "C" fn getter(
    ctx: JSContextRef,
    global: JSObjectRef,
    name: JSStringRef,
    _: *mut JSValueRef,
) -> JSValueRef {
    assert!(unsafe { JSStringIsEqualToUTF8CString(name, c"answer".as_ptr()) });
    assert_eq!(
        unsafe { JSObjectGetPrivate(global) },
        0x1234usize as *mut c_void
    );
    unsafe { JSValueMakeNumber(ctx, 42.0) }
}

#[test]
fn global_class_installs_static_callbacks_and_lifecycle() {
    INITIALIZATIONS.store(0, Ordering::Relaxed);
    FINALIZATIONS.store(0, Ordering::Relaxed);
    let values = [
        JSStaticValue {
            name: c"answer".as_ptr(),
            getProperty: Some(getter),
            setProperty: None,
            attributes: JS_PROPERTY_ATTRIBUTE_READ_ONLY,
        },
        JSStaticValue {
            name: ptr::null(),
            getProperty: None,
            setProperty: None,
            attributes: 0,
        },
    ];
    unsafe {
        let class = JSClassCreate(&JSClassDefinition {
            className: c"Global".as_ptr(),
            staticValues: values.as_ptr(),
            initialize: Some(initialize),
            finalize: Some(finalize),
            privateData: 0x1234usize as *mut c_void,
            ..kJSClassDefinitionEmpty
        });
        let ctx = JSGlobalContextCreate(class);
        assert!(!ctx.is_null());
        assert_eq!(INITIALIZATIONS.load(Ordering::Relaxed), 1);
        JSClassRelease(class);
        let global = JSContextGetGlobalObject(ctx);
        let name = JSStringCreateWithUTF8CString(c"answer".as_ptr());
        let mut exception = ptr::null_mut();
        let value = JSObjectGetProperty(ctx, global, name, &mut exception);
        assert!(exception.is_null());
        assert_eq!(JSValueToNumber(ctx, value, &mut exception), 42.0);
        assert!(exception.is_null());
        JSStringRelease(name);
        JSGlobalContextRelease(ctx);
        assert_eq!(FINALIZATIONS.load(Ordering::Relaxed), 1);
    }
}
