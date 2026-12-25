#![cfg(feature = "javascript")]

use core::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

use neo_ultralight::javascript::*;
use neo_ultralight::javascript_class::*;
use neo_ultralight::javascript_java::*;
use neo_ultralight::javascript_object::*;

static FINALIZATIONS: AtomicUsize = AtomicUsize::new(0);
static SETTER_CALLS: AtomicUsize = AtomicUsize::new(0);
static SETTER_VALUE: AtomicPtr<NeoJSValue> = AtomicPtr::new(ptr::null_mut());

unsafe extern "C" fn finalize(_: JSObjectRef) {
    FINALIZATIONS.fetch_add(1, Ordering::Relaxed);
}

unsafe extern "C" fn consume_setter(
    _: JSContextRef,
    _: JSObjectRef,
    name: JSStringRef,
    value: JSValueRef,
    _: *mut JSValueRef,
) -> bool {
    assert!(unsafe { JSStringIsEqualToUTF8CString(name, c"nested".as_ptr()) });
    SETTER_CALLS.fetch_add(1, Ordering::Relaxed);
    SETTER_VALUE.store(value, Ordering::Relaxed);
    true
}

unsafe fn key(ctx: JSContextRef, name: &core::ffi::CStr) -> JSValueRef {
    let string = unsafe { JSStringCreateWithUTF8CString(name.as_ptr()) };
    let key = unsafe { JSValueMakeString(ctx, string) };
    unsafe { JSStringRelease(string) };
    key
}

unsafe fn set_for_key(
    ctx: JSContextRef,
    object: JSObjectRef,
    key: JSValueRef,
    value: JSValueRef,
    attributes: JSPropertyAttributes,
) {
    let mut exception = ptr::null_mut();
    unsafe { JSObjectSetPropertyForKey(ctx, object, key, value, attributes, &mut exception) };
    assert!(exception.is_null());
}

#[test]
fn new_property_preserves_the_assigned_object() {
    unsafe {
        let ctx = JSGlobalContextCreate(ptr::null_mut());
        let object = JSObjectMake(ctx, ptr::null_mut(), ptr::null_mut());
        let nested = JSObjectMake(ctx, ptr::null_mut(), ptr::null_mut());
        let key = key(ctx, c"nested");

        set_for_key(
            ctx,
            object,
            key,
            nested,
            JS_PROPERTY_ATTRIBUTE_READ_ONLY | JS_PROPERTY_ATTRIBUTE_DONT_ENUM,
        );
        let mut exception = ptr::null_mut();
        let actual = JSObjectGetPropertyForKey(ctx, object, key, &mut exception);
        assert!(exception.is_null());
        assert!(JSValueIsStrictEqual(ctx, actual, nested));
        assert!(JSObjectHasPropertyForKey(ctx, object, key, &mut exception));
        assert!(exception.is_null());

        JSGlobalContextRelease(ctx);
    }
}

#[test]
fn nested_object_is_released_once_with_its_context() {
    FINALIZATIONS.store(0, Ordering::Relaxed);
    unsafe {
        let class = JSClassCreate(&JSClassDefinition {
            className: c"NestedLifetime".as_ptr(),
            finalize: Some(finalize),
            ..kJSClassDefinitionEmpty
        });
        let ctx = JSGlobalContextCreate(ptr::null_mut());
        let object = JSObjectMake(ctx, ptr::null_mut(), ptr::null_mut());
        let nested = JSObjectMake(ctx, class, ptr::null_mut());
        let key = key(ctx, c"nested");

        set_for_key(ctx, object, key, nested, JS_PROPERTY_ATTRIBUTE_NONE);
        JSGarbageCollect(ctx);
        assert_eq!(FINALIZATIONS.load(Ordering::Relaxed), 0);

        JSClassRelease(class);
        JSGlobalContextRelease(ctx);
        assert_eq!(FINALIZATIONS.load(Ordering::Relaxed), 1);
    }
}

#[test]
fn callback_setter_consumes_assignment_without_defining_an_own_property() {
    SETTER_CALLS.store(0, Ordering::Relaxed);
    SETTER_VALUE.store(ptr::null_mut(), Ordering::Relaxed);
    unsafe {
        let class = JSClassCreate(&JSClassDefinition {
            className: c"SetterLifetime".as_ptr(),
            setProperty: Some(consume_setter),
            ..kJSClassDefinitionEmpty
        });
        let ctx = JSGlobalContextCreate(ptr::null_mut());
        let object = JSObjectMake(ctx, class, ptr::null_mut());
        let nested = JSObjectMake(ctx, ptr::null_mut(), ptr::null_mut());
        let key = key(ctx, c"nested");

        set_for_key(ctx, object, key, nested, JS_PROPERTY_ATTRIBUTE_NONE);
        assert_eq!(SETTER_CALLS.load(Ordering::Relaxed), 1);
        assert!(JSValueIsStrictEqual(
            ctx,
            SETTER_VALUE.load(Ordering::Relaxed),
            nested,
        ));

        let mut exception = ptr::null_mut();
        assert!(!JSObjectHasPropertyForKey(ctx, object, key, &mut exception));
        assert!(exception.is_null());
        let actual = JSObjectGetPropertyForKey(ctx, object, key, &mut exception);
        assert!(exception.is_null());
        assert!(JSValueIsUndefined(ctx, actual));

        JSClassRelease(class);
        JSGlobalContextRelease(ctx);
    }
}

#[test]
fn ordinary_private_data_is_isolated_by_context() {
    unsafe {
        let first_context = JSGlobalContextCreate(ptr::null_mut());
        let second_context = JSGlobalContextCreate(ptr::null_mut());
        let first = JSObjectMake(first_context, ptr::null_mut(), ptr::null_mut());
        let second = JSObjectMake(second_context, ptr::null_mut(), ptr::null_mut());
        let first_token = 0x1001usize as *mut c_void;
        let second_token = 0x2002usize as *mut c_void;

        assert!(JSObjectSetPrivate(first, first_token));
        assert!(JSObjectSetPrivate(second, second_token));
        assert_eq!(JSObjectGetPrivate(first), first_token);
        assert_eq!(JSObjectGetPrivate(second), second_token);
        assert!(
            JSObjectGetPrivate(JSObjectMake(
                second_context,
                ptr::null_mut(),
                ptr::null_mut(),
            ))
            .is_null()
        );
        assert!(
            JSObjectGetPrivate(JSObjectMake(
                first_context,
                ptr::null_mut(),
                ptr::null_mut(),
            ))
            .is_null()
        );

        let replacement = 0x3003usize as *mut c_void;
        assert!(JSObjectSetPrivate(first, replacement));
        assert_eq!(JSObjectGetPrivate(first), replacement);
        assert_eq!(JSObjectGetPrivate(second), second_token);

        assert!(JSObjectSetPrivate(first, ptr::null_mut()));
        assert!(JSObjectGetPrivate(first).is_null());
        assert_eq!(JSObjectGetPrivate(second), second_token);

        JSGlobalContextRelease(first_context);
        assert_eq!(JSObjectGetPrivate(second), second_token);
        JSGlobalContextRelease(second_context);
    }
}

#[test]
fn ordinary_private_data_does_not_leak_to_a_reused_object_address() {
    unsafe {
        let context = JSGlobalContextCreate(ptr::null_mut());
        let token = 0x1001usize as *mut c_void;

        // A context-owned handle stays live after Unprotect. If a future
        // implementation releases unreachable handles earlier, allocator
        // reuse must still not expose this object's private data to another.
        for _ in 0..1024 {
            let original = JSObjectMake(context, ptr::null_mut(), ptr::null_mut());
            assert!(JSObjectSetPrivate(original, token));
            JSValueProtect(context, original);
            JSValueUnprotect(context, original);
            JSGarbageCollect(context);

            let replacement = JSObjectMake(context, ptr::null_mut(), ptr::null_mut());
            assert!(
                JSObjectGetPrivate(replacement).is_null(),
                "a newly allocated object inherited stale private data"
            );
            // Unprotect does not invalidate a C handle; the context owns one
            // QuickJS reference until it is released. Since original remains
            // reachable here, it is still the same live object after GC.
            assert_eq!(JSObjectGetPrivate(original), token);
            // The assertions verify that the live original retains its data
            // while a distinct object never inherits the association.
        }

        JSGlobalContextRelease(context);
    }
}
