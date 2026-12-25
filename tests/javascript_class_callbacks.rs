#![cfg(feature = "javascript")]

use core::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

use neo_ultralight::javascript::*;
use neo_ultralight::javascript_class::*;
use neo_ultralight::javascript_java::*;
use neo_ultralight::javascript_object::*;

static INITIALIZATIONS: AtomicUsize = AtomicUsize::new(0);
static FINALIZATIONS: AtomicUsize = AtomicUsize::new(0);
static EXPECTED_EXCEPTION: AtomicPtr<NeoJSValue> = AtomicPtr::new(ptr::null_mut());

unsafe extern "C" fn initialize(_: JSContextRef, _: JSObjectRef) {
    INITIALIZATIONS.fetch_add(1, Ordering::Relaxed);
}

unsafe extern "C" fn finalize(_: JSObjectRef) {
    FINALIZATIONS.fetch_add(1, Ordering::Relaxed);
}

unsafe extern "C" fn throwing_getter(
    _: JSContextRef,
    _: JSObjectRef,
    _: JSStringRef,
    exception: *mut JSValueRef,
) -> JSValueRef {
    unsafe { *exception = EXPECTED_EXCEPTION.load(Ordering::Relaxed) };
    ptr::null_mut()
}

unsafe extern "C" fn throwing_setter(
    _: JSContextRef,
    _: JSObjectRef,
    _: JSStringRef,
    _: JSValueRef,
    exception: *mut JSValueRef,
) -> bool {
    unsafe { *exception = EXPECTED_EXCEPTION.load(Ordering::Relaxed) };
    false
}

unsafe extern "C" fn throwing_delete(
    _: JSContextRef,
    _: JSObjectRef,
    _: JSStringRef,
    exception: *mut JSValueRef,
) -> bool {
    unsafe { *exception = EXPECTED_EXCEPTION.load(Ordering::Relaxed) };
    false
}

unsafe fn key(ctx: JSContextRef) -> JSValueRef {
    let name = unsafe { JSStringCreateWithUTF8CString(c"key".as_ptr()) };
    let key = unsafe { JSValueMakeString(ctx, name) };
    unsafe { JSStringRelease(name) };
    key
}

#[test]
fn constructor_runs_inherited_lifecycle_callbacks_once() {
    INITIALIZATIONS.store(0, Ordering::Relaxed);
    FINALIZATIONS.store(0, Ordering::Relaxed);
    let definition = JSClassDefinition {
        className: c"Lifecycle".as_ptr(),
        initialize: Some(initialize),
        finalize: Some(finalize),
        ..kJSClassDefinitionEmpty
    };
    unsafe {
        let class = JSClassCreate(&definition);
        let context = JSGlobalContextCreate(ptr::null_mut());
        let constructor = JSObjectMakeConstructor(context, class, None);
        assert!(!constructor.is_null());
        assert_eq!(INITIALIZATIONS.load(Ordering::Relaxed), 1);
        JSClassRelease(class);
        JSGlobalContextRelease(context);
        assert_eq!(FINALIZATIONS.load(Ordering::Relaxed), 1);
    }
}

#[test]
fn constructor_copies_a_caller_owned_class_name() {
    let name = std::ffi::CString::new("DynamicConstructorName").unwrap();
    let class = unsafe {
        JSClassCreate(&JSClassDefinition {
            className: name.as_ptr(),
            ..kJSClassDefinitionEmpty
        })
    };
    drop(name);
    // Reuse the released allocation before reading the derived class name.
    let _reuse = vec![b'X'; 128];
    unsafe {
        let context = JSGlobalContextCreate(ptr::null_mut());
        let constructor = JSObjectMakeConstructor(context, class, None);
        assert!(!constructor.is_null());
        JSClassRelease(class);
        JSGlobalContextRelease(context);
    }
}

unsafe extern "C" fn static_getter(
    ctx: JSContextRef,
    object: JSObjectRef,
    name: JSStringRef,
    _: *mut JSValueRef,
) -> JSValueRef {
    assert!(unsafe { JSStringIsEqualToUTF8CString(name, c"retained".as_ptr()) });
    assert_eq!(
        unsafe { JSObjectGetPrivate(object) },
        0x1234usize as *mut c_void
    );
    JSValueMakeNumber(ctx, 42.0)
}

#[test]
fn static_accessor_keeps_its_host_object_alive() {
    let values = [
        JSStaticValue {
            name: c"retained".as_ptr(),
            getProperty: Some(static_getter),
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
            className: c"RetainedStatic".as_ptr(),
            staticValues: values.as_ptr(),
            ..kJSClassDefinitionEmpty
        });
        let context = JSGlobalContextCreate(ptr::null_mut());
        let object = JSObjectMake(context, class.cast(), 0x1234usize as *mut c_void);
        let name = JSStringCreateWithUTF8CString(c"retained".as_ptr());
        let mut exception = ptr::null_mut();
        let holder = JSObjectMake(context, ptr::null_mut(), ptr::null_mut());
        let holder_name = JSStringCreateWithUTF8CString(c"host".as_ptr());
        JSObjectSetProperty(context, holder, holder_name, object, 0, &mut exception);
        assert!(exception.is_null());
        JSValueProtect(context, object);
        JSValueUnprotect(context, object);
        JSGarbageCollect(context);

        let retained = JSObjectGetProperty(context, holder, holder_name, &mut exception);
        assert!(exception.is_null());
        let result = JSObjectGetProperty(context, retained, name, &mut exception);
        assert!(exception.is_null());
        assert_eq!(JSValueToNumber(context, result, &mut exception), 42.0);
        assert!(exception.is_null());
        JSStringRelease(holder_name);
        JSStringRelease(name);
        JSClassRelease(class);
        JSGlobalContextRelease(context);
    }
}

static GC_FINALIZATIONS: AtomicUsize = AtomicUsize::new(0);
static PRIVATE_TOKEN: usize = 0;

unsafe extern "C" fn finalize_with_private_data(object: JSObjectRef) {
    let expected = (&raw const PRIVATE_TOKEN).cast_mut().cast::<c_void>();
    assert_eq!(unsafe { JSObjectGetPrivate(object) }, expected);
    assert!(unsafe { JSObjectSetPrivate(object, ptr::null_mut()) });
    assert!(unsafe { JSObjectGetPrivate(object) }.is_null());
    GC_FINALIZATIONS.fetch_add(1, Ordering::Relaxed);
}

#[test]
fn gc_finalizer_can_read_and_clear_private_data() {
    GC_FINALIZATIONS.store(0, Ordering::Relaxed);
    unsafe {
        let class = JSClassCreate(&JSClassDefinition {
            className: c"GCPrivateData".as_ptr(),
            finalize: Some(finalize_with_private_data),
            ..kJSClassDefinitionEmpty
        });
        let context = JSGlobalContextCreate(ptr::null_mut());
        let object = JSObjectMake(
            context,
            class,
            (&raw const PRIVATE_TOKEN).cast_mut().cast::<c_void>(),
        );
        JSValueProtect(context, object);
        JSValueUnprotect(context, object);
        JSGarbageCollect(context);
        // Stable C handles intentionally remain roots until the context closes.
        assert_eq!(GC_FINALIZATIONS.load(Ordering::Relaxed), 0);
        JSClassRelease(class);
        JSGlobalContextRelease(context);
        assert_eq!(GC_FINALIZATIONS.load(Ordering::Relaxed), 1);
    }
}

#[test]
fn object_class_checks_walk_parent_chain() {
    unsafe {
        let grandparent = JSClassCreate(&JSClassDefinition {
            className: c"Grandparent".as_ptr(),
            ..kJSClassDefinitionEmpty
        });
        let parent = JSClassCreate(&JSClassDefinition {
            className: c"Parent".as_ptr(),
            parentClass: grandparent,
            ..kJSClassDefinitionEmpty
        });
        let child = JSClassCreate(&JSClassDefinition {
            className: c"Child".as_ptr(),
            parentClass: parent,
            ..kJSClassDefinitionEmpty
        });
        let unrelated = JSClassCreate(&JSClassDefinition {
            className: c"Unrelated".as_ptr(),
            ..kJSClassDefinitionEmpty
        });
        let context = JSGlobalContextCreate(ptr::null_mut());
        let object = JSObjectMake(context, child, ptr::null_mut());
        assert!(!object.is_null());
        assert!(JSValueIsObjectOfClass(context, object, child));
        assert!(JSValueIsObjectOfClass(context, object, parent));
        assert!(JSValueIsObjectOfClass(context, object, grandparent));
        assert!(!JSValueIsObjectOfClass(context, object, unrelated));
        JSClassRelease(unrelated);
        JSClassRelease(child);
        JSClassRelease(parent);
        JSClassRelease(grandparent);
        JSGlobalContextRelease(context);
    }
}

#[test]
fn property_callbacks_preserve_exception_identity() {
    unsafe {
        let context = JSGlobalContextCreate(ptr::null_mut());
        EXPECTED_EXCEPTION.store(
            JSValueMakeString(context, JSStringCreateWithUTF8CString(c"expected".as_ptr())),
            Ordering::Relaxed,
        );
        let key = key(context);
        let definition = JSClassDefinition {
            className: c"PropertyErrors".as_ptr(),
            getProperty: Some(throwing_getter),
            setProperty: Some(throwing_setter),
            deleteProperty: Some(throwing_delete),
            ..kJSClassDefinitionEmpty
        };
        let class = JSClassCreate(&definition);
        let object = JSObjectMake(context, class, ptr::null_mut());
        let value = JSValueMakeNumber(context, 1.0);
        let expected = EXPECTED_EXCEPTION.load(Ordering::Relaxed);
        let mut exception = ptr::null_mut();

        assert!(!JSObjectHasPropertyForKey(
            context,
            object,
            key,
            &mut exception
        ));
        assert!(
            JSValueIsStrictEqual(context, exception, expected),
            "hasProperty fallback"
        );

        exception = ptr::null_mut();
        JSObjectSetPropertyForKey(context, object, key, value, 0, &mut exception);
        assert!(
            JSValueIsStrictEqual(context, exception, expected),
            "setProperty"
        );

        exception = ptr::null_mut();
        assert!(!JSObjectDeletePropertyForKey(
            context,
            object,
            key,
            &mut exception
        ));
        assert!(
            JSValueIsStrictEqual(context, exception, expected),
            "deleteProperty"
        );

        JSClassRelease(class);
        JSGlobalContextRelease(context);
        EXPECTED_EXCEPTION.store(ptr::null_mut(), Ordering::Relaxed);
    }
}

#[test]
fn class_identity_and_private_data_are_isolated_by_context() {
    unsafe {
        let first_class = JSClassCreate(&JSClassDefinition {
            className: c"FirstContextClass".as_ptr(),
            ..kJSClassDefinitionEmpty
        });
        let second_class = JSClassCreate(&JSClassDefinition {
            className: c"SecondContextClass".as_ptr(),
            ..kJSClassDefinitionEmpty
        });
        let first_context = JSGlobalContextCreate(ptr::null_mut());
        let second_context = JSGlobalContextCreate(ptr::null_mut());
        let first_token = 0x1001usize as *mut c_void;
        let second_token = 0x2002usize as *mut c_void;
        let first = JSObjectMake(first_context, first_class.cast(), first_token);
        let second = JSObjectMake(second_context, second_class.cast(), second_token);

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
        assert!(JSValueIsObjectOfClass(first_context, first, first_class));
        assert!(!JSValueIsObjectOfClass(first_context, first, second_class));
        assert!(JSValueIsObjectOfClass(second_context, second, second_class));
        assert!(!JSValueIsObjectOfClass(second_context, second, first_class));

        let replacement = 0x3003usize as *mut c_void;
        assert!(JSObjectSetPrivate(first, replacement));
        assert_eq!(JSObjectGetPrivate(first), replacement);
        assert_eq!(JSObjectGetPrivate(second), second_token);

        JSClassRelease(first_class);
        JSClassRelease(second_class);
        JSGlobalContextRelease(first_context);
        JSGlobalContextRelease(second_context);
    }
}
