//! JavaScriptCore C API entry points required by ultralight-java's JNI layer.
//!
//! These functions extend the core QuickJS adapter in `javascript.rs`. Class
//! behavior, including callbacks and private data, lives in `javascript_class`.
use crate::ffi;
use crate::javascript::{
    JSContextRef, JSGlobalContextRef, JSObjectRef, JSStringRef, JSType, JSValueRef,
    NeoJSGlobalContext, NeoJSString, c_string, clear_exception_slot, context_ref,
    free_pending_exception, raw_context, set_pending_exception, tracked_value, value_ref,
};
use core::ffi::{c_char, c_int, c_uint, c_void};
use rquickjs::qjs;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CStr;
use std::ptr;
use std::sync::Arc;

struct PrivateData {
    // A strong root would change GC behavior and keep an address occupied.
    // A WeakRef lets lookups detect collection before an address is reused.
    weak_ref: qjs::JSValue,
    data: *mut c_void,
}

thread_local! {
    // Key by both runtime identity and QuickJS object identity. Callers can own
    // several handles for the same object and must see the same private data.
    static PRIVATE_DATA: RefCell<HashMap<(usize, usize), PrivateData>> =
        RefCell::new(HashMap::new());
}

fn clear_raw_exception(ctx: *mut qjs::JSContext) {
    // SAFETY: consumes the pending exception owned by this live context.
    let exception = unsafe { qjs::JS_GetException(ctx) };
    unsafe { qjs::JS_FreeValue(ctx, exception) };
}

fn new_weak_ref(ctx: *mut qjs::JSContext, object: qjs::JSValue) -> Option<qjs::JSValue> {
    // SAFETY: obtains an owned global object in this context.
    let global = unsafe { qjs::JS_GetGlobalObject(ctx) };
    // SAFETY: obtains an owned reference to the standard WeakRef constructor.
    let constructor = unsafe { qjs::JS_GetPropertyStr(ctx, global, c"WeakRef".as_ptr()) };
    unsafe { qjs::JS_FreeValue(ctx, global) };
    if unsafe { qjs::JS_IsException(constructor) } {
        clear_raw_exception(ctx);
        return None;
    }
    // JS_CallConstructor borrows its argument and returns an owned weak ref.
    let weak_ref =
        unsafe { qjs::JS_CallConstructor(ctx, constructor, 1, &object as *const _ as *mut _) };
    unsafe { qjs::JS_FreeValue(ctx, constructor) };
    if unsafe { qjs::JS_IsException(weak_ref) } {
        clear_raw_exception(ctx);
        None
    } else {
        Some(weak_ref)
    }
}

fn weak_ref_target(ctx: *mut qjs::JSContext, weak_ref: qjs::JSValue) -> Option<qjs::JSValue> {
    // SAFETY: WeakRef.prototype.deref is an owned function value.
    let deref = unsafe { qjs::JS_GetPropertyStr(ctx, weak_ref, c"deref".as_ptr()) };
    if unsafe { qjs::JS_IsException(deref) } {
        clear_raw_exception(ctx);
        return None;
    }
    // SAFETY: invokes the intrinsic with the weak ref as its receiver.
    let target = unsafe { qjs::JS_Call(ctx, deref, weak_ref, 0, ptr::null_mut()) };
    unsafe { qjs::JS_FreeValue(ctx, deref) };
    if unsafe { qjs::JS_IsException(target) } {
        clear_raw_exception(ctx);
        None
    } else {
        Some(target)
    }
}

fn ordinary_private_data(value: &crate::javascript::NeoJSValue) -> Option<*mut c_void> {
    if unsafe { qjs::JS_VALUE_GET_TAG(value.raw) } != qjs::JS_TAG_OBJECT {
        return None;
    }
    let pointer = unsafe { qjs::JS_VALUE_GET_PTR(value.raw) } as usize;
    if pointer == 0 {
        return None;
    }
    let key = (value.context as usize, pointer);
    let weak_ref = PRIVATE_DATA.with(|private| {
        private.borrow().get(&key).map(|entry| {
            // Do not call potentially script-overridable WeakRef methods while
            // the side table is borrowed. This duplicate also keeps the weak
            // reference alive if a re-entrant callback clears the association.
            unsafe { qjs::JS_DupValue(value.context, entry.weak_ref) }
        })
    })?;
    let target = weak_ref_target(value.context, weak_ref);
    let matches = target
        .as_ref()
        .is_some_and(|target| unsafe { qjs::JS_IsStrictEqual(value.context, *target, value.raw) });
    if let Some(target) = target {
        // SAFETY: target is an owned value returned by WeakRef.deref.
        unsafe { qjs::JS_FreeValue(value.context, target) };
    }
    let same_association = |entry: &PrivateData| unsafe {
        // SAFETY: both WeakRefs are live values in the value's context.
        qjs::JS_IsStrictEqual(value.context, entry.weak_ref, weak_ref)
    };
    let result = if matches {
        PRIVATE_DATA.with(|private| {
            private
                .borrow()
                .get(&key)
                .filter(|entry| same_association(entry))
                .map(|entry| entry.data)
        })
    } else {
        None
    };
    let stale = if result.is_none() {
        PRIVATE_DATA.with(|private| {
            let mut private = private.borrow_mut();
            if private.get(&key).is_some_and(same_association) {
                private.remove(&key)
            } else {
                None
            }
        })
    } else {
        None
    };
    if let Some(stale) = stale {
        // Remove the entry before freeing it, in case destruction re-enters.
        unsafe { qjs::JS_FreeValue(value.context, stale.weak_ref) };
    }
    // SAFETY: release the duplicate taken before calling WeakRef.deref.
    unsafe { qjs::JS_FreeValue(value.context, weak_ref) };
    result
}

/// Drop private-data associations before their QuickJS objects are destroyed.
/// Call this after class finalization but before draining the context's values.
pub(crate) fn clear_private_data(global: &NeoJSGlobalContext) {
    let raw_ctx = raw_context(global);
    let entries = PRIVATE_DATA.with(|private| {
        let mut private = private.borrow_mut();
        let keys = private
            .keys()
            .filter(|(ctx, _)| *ctx == raw_ctx as usize)
            .copied()
            .collect::<Vec<_>>();
        keys.into_iter()
            .filter_map(|key| private.remove(&key))
            .collect::<Vec<_>>()
    });
    // Do not hold the table borrow across JS_FreeValue: releasing a weak ref
    // may run native finalizers which re-enter this API.
    for entry in entries {
        // SAFETY: each association owns one WeakRef in this live context.
        unsafe { qjs::JS_FreeValue(raw_ctx, entry.weak_ref) };
    }
}

/// # Safety
/// `ctx` must be a live global context. The returned reference must be released.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSGlobalContextRetain(ctx: JSGlobalContextRef) -> JSGlobalContextRef {
    if !ctx.is_null() {
        // SAFETY: contexts are allocated with Arc::into_raw and remain live.
        unsafe { Arc::increment_strong_count(ctx) };
    }
    ctx
}

/// # Safety
/// `global_object_class` must be null or a live `JSClassRef`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSGlobalContextCreate(
    global_object_class: crate::javascript_class::JSClassRef,
) -> JSGlobalContextRef {
    ffi(|| {
        let group = super::javascript::JSContextGroupCreate();
        if group.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: group is a newly created reference and is released exactly once.
        let context = unsafe {
            super::javascript::JSGlobalContextCreateInGroup(group, global_object_class.cast())
        };
        unsafe { super::javascript::JSContextGroupRelease(group) };
        context
    })
}

/// # Safety
/// `chars` must be readable for `length` UTF-16 code units when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringCreateWithCharacters(
    chars: *const u16,
    length: usize,
) -> JSStringRef {
    ffi(|| {
        if chars.is_null() && length != 0 {
            return ptr::null_mut();
        }
        // SAFETY: null is accepted only for an empty string; otherwise the
        // caller guarantees a readable buffer of exactly length code units.
        let chars = if length == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(chars, length) }
        };
        Arc::into_raw(Arc::new(NeoJSString::from_utf16(chars))).cast_mut()
    })
}

/// # Safety
/// `string` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringGetLength(string: JSStringRef) -> usize {
    c_string(string).map_or(0, |string| string.utf16().len())
}

/// # Safety
/// `string` must be live. The returned buffer is borrowed from the string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringGetCharactersPtr(string: JSStringRef) -> *const u16 {
    c_string(string).map_or(ptr::null(), |string| string.utf16().as_ptr())
}

fn make_value(
    ctx: JSContextRef,
    make: impl FnOnce(&NeoJSGlobalContext) -> qjs::JSValue,
) -> JSValueRef {
    ffi(|| {
        // SAFETY: the public caller supplies the context; null is handled.
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return ptr::null_mut();
        };
        let raw = make(global);
        if unsafe { qjs::JS_IsException(raw) } {
            free_pending_exception(global);
            ptr::null_mut()
        } else {
            tracked_value(global, raw)
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn JSValueMakeUndefined(ctx: JSContextRef) -> JSValueRef {
    make_value(ctx, |_| qjs::JS_UNDEFINED)
}

#[unsafe(no_mangle)]
pub extern "C" fn JSValueMakeNull(ctx: JSContextRef) -> JSValueRef {
    make_value(ctx, |_| qjs::JS_NULL)
}

#[unsafe(no_mangle)]
pub extern "C" fn JSValueMakeBoolean(ctx: JSContextRef, value: bool) -> JSValueRef {
    make_value(ctx, |_| if value { qjs::JS_TRUE } else { qjs::JS_FALSE })
}

#[unsafe(no_mangle)]
pub extern "C" fn JSValueMakeNumber(ctx: JSContextRef, value: f64) -> JSValueRef {
    make_value(ctx, |global| {
        // SAFETY: returns an owned immediate or heap number in this context.
        unsafe { qjs::JS_NewNumber(raw_context(global), value) }
    })
}

/// # Safety
/// `ctx` and `string` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueMakeString(ctx: JSContextRef, string: JSStringRef) -> JSValueRef {
    make_value(ctx, |global| {
        let Some(string) = c_string(string) else {
            return qjs::JS_EXCEPTION;
        };
        // SAFETY: the UTF-16 buffer is live for the duration of the copy.
        unsafe {
            qjs::JS_NewStringUTF16(
                raw_context(global),
                string.utf16().as_ptr(),
                string.utf16().len().try_into().expect("string is too long"),
            )
        }
    })
}

/// # Safety
/// `ctx` must be live and `description` must be null or a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueMakeSymbol(
    ctx: JSContextRef,
    description: JSStringRef,
) -> JSValueRef {
    make_value(ctx, |global| {
        let Some(description) = c_string(description) else {
            return qjs::JS_EXCEPTION;
        };
        let text = description.text();
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        // SAFETY: bytes are NUL-terminated and copied by JS_NewSymbol.
        unsafe { qjs::JS_NewSymbol(raw_context(global), bytes.as_ptr().cast::<c_char>(), false) }
    })
}

/// # Safety
/// `ctx` and `json` must be live. Invalid JSON produces a null handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueMakeFromJSONString(
    ctx: JSContextRef,
    json: JSStringRef,
) -> JSValueRef {
    make_value(ctx, |global| {
        let Some(json) = c_string(json) else {
            return qjs::JS_EXCEPTION;
        };
        // SAFETY: JSON is copied for its exact UTF-8 length; an interior NUL is
        // data rather than a terminator because QuickJS receives the length.
        unsafe {
            qjs::JS_ParseJSON(
                raw_context(global),
                json.text().as_ptr().cast(),
                json.text().len().try_into().expect("JSON is too long"),
                c"json".as_ptr(),
            )
        }
    })
}

/// # Safety
/// `ctx` must be live. A non-null class must have been created by JSClassCreate.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectMake(
    ctx: JSContextRef,
    js_class: crate::javascript_class::JSClassRef,
    data: *mut c_void,
) -> JSObjectRef {
    // SAFETY: the standard ABI carries the class handle directly.
    let object = unsafe { crate::javascript_class::NeoJSObjectMakeWithClass(ctx, js_class, data) };
    if !object.is_null() {
        // SAFETY: object was just created by this function.
        unsafe { JSObjectSetPrivate(object, data) };
    }
    object
}

fn raw_arguments(argument_count: usize, arguments: *const JSValueRef) -> Option<Vec<qjs::JSValue>> {
    if argument_count == 0 {
        return Some(Vec::new());
    }
    if arguments.is_null() || argument_count > c_int::MAX as usize {
        return None;
    }
    // SAFETY: the C caller guarantees an array of argument_count handles.
    let arguments = unsafe { std::slice::from_raw_parts(arguments, argument_count) };
    arguments
        .iter()
        .map(|value| {
            // SAFETY: every non-null argument must be a live handle.
            unsafe { value_ref(*value) }.map(|value| value.raw)
        })
        .collect()
}

fn construct(
    ctx: JSContextRef,
    name: &'static CStr,
    argument_count: usize,
    arguments: *const JSValueRef,
    exception: *mut JSValueRef,
) -> JSObjectRef {
    ffi(|| {
        clear_exception_slot(exception);
        // SAFETY: null contexts and argument handles are handled explicitly.
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return ptr::null_mut();
        };
        let Some(arguments) = raw_arguments(argument_count, arguments) else {
            return ptr::null_mut();
        };
        let raw_ctx = raw_context(global);
        // SAFETY: obtains an owned global object used to locate the constructor.
        let global_object = unsafe { qjs::JS_GetGlobalObject(raw_ctx) };
        // SAFETY: retrieves an owned reference to an intrinsic constructor.
        let constructor = unsafe { qjs::JS_GetPropertyStr(raw_ctx, global_object, name.as_ptr()) };
        // SAFETY: the global object reference is no longer needed.
        unsafe { qjs::JS_FreeValue(raw_ctx, global_object) };
        if unsafe { qjs::JS_IsException(constructor) } {
            set_pending_exception(global, exception);
            return ptr::null_mut();
        }
        // SAFETY: constructor belongs to raw_ctx and raw_arguments only borrowed
        // its values. QuickJS does not take ownership of the argument buffer.
        let result = unsafe {
            qjs::JS_CallConstructor(
                raw_ctx,
                constructor,
                arguments.len() as c_int,
                arguments.as_ptr().cast_mut(),
            )
        };
        // SAFETY: the constructor reference is no longer needed.
        unsafe { qjs::JS_FreeValue(raw_ctx, constructor) };
        if unsafe { qjs::JS_IsException(result) } {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            tracked_value(global, result)
        }
    })
}

/// # Safety
/// All non-null handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectMakeArray(
    ctx: JSContextRef,
    argument_count: usize,
    arguments: *const JSValueRef,
    exception: *mut JSValueRef,
) -> JSObjectRef {
    ffi(|| {
        clear_exception_slot(exception);
        // SAFETY: null contexts and argument handles are handled explicitly.
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return ptr::null_mut();
        };
        let Some(arguments) = raw_arguments(argument_count, arguments) else {
            return ptr::null_mut();
        };
        // JS_NewArrayFrom takes ownership of every input reference, including
        // on failure, so duplicate each borrowed argument before the call.
        let owned: Vec<_> = arguments
            .into_iter()
            .map(|value| {
                // SAFETY: value is live in this context.
                unsafe { qjs::JS_DupValue(raw_context(global), value) }
            })
            .collect();
        // SAFETY: ownership of the duplicate references transfers to QuickJS.
        let result = unsafe {
            qjs::JS_NewArrayFrom(raw_context(global), owned.len() as c_int, owned.as_ptr())
        };
        if unsafe { qjs::JS_IsException(result) } {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            tracked_value(global, result)
        }
    })
}

/// # Safety
/// All non-null handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectMakeDate(
    ctx: JSContextRef,
    argument_count: usize,
    arguments: *const JSValueRef,
    exception: *mut JSValueRef,
) -> JSObjectRef {
    construct(ctx, c"Date", argument_count, arguments, exception)
}

/// # Safety
/// All non-null handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectMakeError(
    ctx: JSContextRef,
    argument_count: usize,
    arguments: *const JSValueRef,
    exception: *mut JSValueRef,
) -> JSObjectRef {
    construct(ctx, c"Error", argument_count, arguments, exception)
}

/// # Safety
/// All non-null handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectMakeRegExp(
    ctx: JSContextRef,
    argument_count: usize,
    arguments: *const JSValueRef,
    exception: *mut JSValueRef,
) -> JSObjectRef {
    construct(ctx, c"RegExp", argument_count, arguments, exception)
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSCheckScriptSyntax(
    ctx: JSContextRef,
    script: JSStringRef,
    _source_url: JSStringRef,
    _starting_line_number: c_int,
    exception: *mut JSValueRef,
) -> bool {
    ffi(|| {
        clear_exception_slot(exception);
        // SAFETY: null handles are handled; live handles belong to ctx by contract.
        let (Some(global), Some(script)) = (unsafe { context_ref(ctx) }, c_string(script)) else {
            return false;
        };
        // SAFETY: compiles without executing and returns an owned function value.
        let result = unsafe {
            qjs::JS_Eval(
                raw_context(global),
                script.text().as_ptr().cast(),
                script.text().len().try_into().expect("script is too long"),
                c"check_syntax".as_ptr(),
                (qjs::JS_EVAL_TYPE_GLOBAL | qjs::JS_EVAL_FLAG_COMPILE_ONLY) as c_int,
            )
        };
        if unsafe { qjs::JS_IsException(result) } {
            set_pending_exception(global, exception);
            false
        } else {
            // SAFETY: compilation result is an owned reference not exposed to C.
            unsafe { qjs::JS_FreeValue(raw_context(global), result) };
            true
        }
    })
}

/// # Safety
/// `ctx` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSGarbageCollect(ctx: JSContextRef) {
    // SAFETY: null is handled; a live QuickJS context yields its live runtime.
    if let Some(global) = unsafe { context_ref(ctx) } {
        unsafe { qjs::JS_RunGC(qjs::JS_GetRuntime(raw_context(global))) };
    }
}

/// Protect is a GC root in addition to the stable context-owned handle.
/// Unprotect never invalidates the handle; the context releases it on teardown.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueProtect(_ctx: JSContextRef, value: JSValueRef) {
    if let Some(value) = unsafe { value.as_mut() } {
        if !unsafe { qjs::JS_IsUndefined(value.raw) } {
            value.protect_count = value.protect_count.saturating_add(1);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueUnprotect(_ctx: JSContextRef, value: JSValueRef) {
    if let Some(value) = unsafe { value.as_mut() } {
        value.protect_count = value.protect_count.saturating_sub(1);
    }
}

/// # Safety
/// `ctx` and `value` must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueGetType(_ctx: JSContextRef, value: JSValueRef) -> JSType {
    let Some(value) = (unsafe { value_ref(value) }) else {
        return JSType::Undefined;
    };
    // SAFETY: these predicates only inspect the live value's tag.
    unsafe {
        if qjs::JS_IsUndefined(value.raw) {
            JSType::Undefined
        } else if qjs::JS_IsNull(value.raw) {
            JSType::Null
        } else if qjs::JS_IsBool(value.raw) {
            JSType::Boolean
        } else if qjs::JS_IsNumber(value.raw) {
            JSType::Number
        } else if qjs::JS_IsString(value.raw) {
            JSType::String
        } else if qjs::JS_IsSymbol(value.raw) {
            JSType::Symbol
        } else if matches!(
            qjs::JS_VALUE_GET_TAG(value.raw),
            qjs::JS_TAG_BIG_INT | qjs::JS_TAG_SHORT_BIG_INT
        ) {
            JSType::BigInt
        } else {
            JSType::Object
        }
    }
}

/// # Safety
/// `ctx` and `value` must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsSymbol(_ctx: JSContextRef, value: JSValueRef) -> bool {
    // SAFETY: null is handled and the predicate only inspects the value tag.
    unsafe { value_ref(value) }.is_some_and(|value| unsafe { qjs::JS_IsSymbol(value.raw) })
}

/// # Safety
/// `ctx` and `value` must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsArray(ctx: JSContextRef, value: JSValueRef) -> bool {
    let (Some(global), Some(value)) = (unsafe { context_ref(ctx) }, unsafe { value_ref(value) })
    else {
        return false;
    };
    let ctx = raw_context(global);
    // SAFETY: every value inspected below is owned, including the initial duplicate
    // and each reference returned by JS_GetProxyTarget (which internally duplicates).
    let mut current = unsafe { qjs::JS_DupValue(ctx, value.raw) };
    let mut result = false;
    // QuickJS's public JS_IsArray checks the concrete class; unwrap proxies to
    // match JavaScriptCore and Array.isArray semantics for proxy targets.
    for _ in 0..1024 {
        if unsafe { qjs::JS_IsArray(current) } {
            result = true;
            break;
        }
        if !unsafe { qjs::JS_IsProxy(current) } {
            break;
        }
        let target = unsafe { qjs::JS_GetProxyTarget(ctx, current) };
        unsafe { qjs::JS_FreeValue(ctx, current) };
        if unsafe { qjs::JS_IsException(target) } {
            free_pending_exception(global);
            return false;
        }
        current = target;
    }
    // SAFETY: releases whichever owned initial value or proxy target remains.
    unsafe { qjs::JS_FreeValue(ctx, current) };
    result
}

/// # Safety
/// `ctx` and `value` must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsDate(_ctx: JSContextRef, value: JSValueRef) -> bool {
    // SAFETY: null is handled and QuickJS checks the object's class.
    unsafe { value_ref(value) }.is_some_and(|value| unsafe { qjs::JS_IsDate(value.raw) })
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsEqual(
    ctx: JSContextRef,
    left: JSValueRef,
    right: JSValueRef,
    exception: *mut JSValueRef,
) -> bool {
    ffi(|| {
        clear_exception_slot(exception);
        // SAFETY: null handles are handled; live values belong to ctx by contract.
        let (Some(global), Some(left), Some(right)) = (
            unsafe { context_ref(ctx) },
            unsafe { value_ref(left) },
            unsafe { value_ref(right) },
        ) else {
            return false;
        };
        // SAFETY: performs JavaScript abstract equality and reports coercion errors.
        let result = unsafe { qjs::JS_IsEqual(raw_context(global), left.raw, right.raw) };
        if result < 0 {
            set_pending_exception(global, exception);
            false
        } else {
            result != 0
        }
    })
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsStrictEqual(
    ctx: JSContextRef,
    left: JSValueRef,
    right: JSValueRef,
) -> bool {
    let (Some(global), Some(left), Some(right)) = (
        unsafe { context_ref(ctx) },
        unsafe { value_ref(left) },
        unsafe { value_ref(right) },
    ) else {
        return false;
    };
    // SAFETY: performs strict equality without coercing either operand.
    unsafe { qjs::JS_IsStrictEqual(raw_context(global), left.raw, right.raw) }
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsInstanceOfConstructor(
    ctx: JSContextRef,
    value: JSValueRef,
    constructor: JSObjectRef,
    exception: *mut JSValueRef,
) -> bool {
    ffi(|| {
        clear_exception_slot(exception);
        // SAFETY: null handles are handled; live values belong to ctx by contract.
        let (Some(global), Some(value), Some(constructor)) = (
            unsafe { context_ref(ctx) },
            unsafe { value_ref(value) },
            unsafe { value_ref(constructor) },
        ) else {
            return false;
        };
        // SAFETY: implements the JavaScript instanceof operation.
        let result =
            unsafe { qjs::JS_IsInstanceOf(raw_context(global), value.raw, constructor.raw) };
        if result < 0 {
            set_pending_exception(global, exception);
            false
        } else {
            result != 0
        }
    })
}

/// # Safety
/// `ctx` and `value` must be live and compatible. The result is caller-owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueCreateJSONString(
    ctx: JSContextRef,
    value: JSValueRef,
    indent: c_uint,
    exception: *mut JSValueRef,
) -> JSStringRef {
    ffi(|| {
        clear_exception_slot(exception);
        // SAFETY: null handles are handled; live values belong to ctx by contract.
        let (Some(global), Some(value)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(value) })
        else {
            return ptr::null_mut();
        };
        let raw_ctx = raw_context(global);
        // SAFETY: creates the owned spacing argument consumed by this scope.
        let space = unsafe { qjs::JS_NewNumber(raw_ctx, f64::from(indent)) };
        // SAFETY: JSONStringify owns its result and borrows all three inputs.
        let json = unsafe { qjs::JS_JSONStringify(raw_ctx, value.raw, qjs::JS_UNDEFINED, space) };
        // SAFETY: the spacing argument is no longer needed.
        unsafe { qjs::JS_FreeValue(raw_ctx, space) };
        if unsafe { qjs::JS_IsException(json) } {
            set_pending_exception(global, exception);
            return ptr::null_mut();
        }
        // JSON.stringify returns undefined for unsupported root values. The JSC
        // contract returns null in that case without an exception.
        if unsafe { qjs::JS_IsUndefined(json) } {
            unsafe { qjs::JS_FreeValue(raw_ctx, json) };
            return ptr::null_mut();
        }
        let mut length = 0;
        // SAFETY: the returned UTF-16 buffer preserves lone surrogates.
        let buffer = unsafe { qjs::JS_ToCStringLenUTF16(raw_ctx, &mut length, json) };
        let result = if buffer.is_null() {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            // SAFETY: buffer contains exactly length UTF-16 code units.
            let chars = unsafe {
                std::slice::from_raw_parts(
                    buffer,
                    length
                        .try_into()
                        .expect("JSON is too long for this platform"),
                )
            };
            Arc::into_raw(Arc::new(NeoJSString::from_utf16(chars))).cast_mut()
        };
        if !buffer.is_null() {
            // SAFETY: releases the buffer returned by JS_ToCStringLenUTF16.
            unsafe { qjs::JS_FreeCStringUTF16(raw_ctx, buffer) };
        }
        // SAFETY: releases the owned JSON string.
        unsafe { qjs::JS_FreeValue(raw_ctx, json) };
        result
    })
}

/// # Safety
/// All supplied strings and argument handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectMakeFunction(
    ctx: JSContextRef,
    name: JSStringRef,
    parameter_count: c_uint,
    parameter_names: *const JSStringRef,
    body: JSStringRef,
    _source_url: JSStringRef,
    _starting_line_number: c_int,
    exception: *mut JSValueRef,
) -> JSObjectRef {
    ffi(|| {
        clear_exception_slot(exception);
        let Some(body) = c_string(body) else {
            return ptr::null_mut();
        };
        if parameter_count > 0 && parameter_names.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: the caller supplies exactly parameter_count string handles.
        let names = if parameter_count == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(parameter_names, parameter_count as usize) }
        };
        let mut parameters = Vec::with_capacity(names.len());
        for name in names {
            let Some(name) = c_string(*name) else {
                return ptr::null_mut();
            };
            parameters.push(name.text());
        }
        let name = c_string(name).map_or("", NeoJSString::text);
        let source = format!(
            "(function {name}({}) {{\n{}\n}})",
            parameters.join(","),
            body.text()
        );
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return ptr::null_mut();
        };
        // SAFETY: source is copied for its exact length and only compiled/evaluated
        // in this context; the resulting function object is owned by this call.
        let function = unsafe {
            qjs::JS_Eval(
                raw_context(global),
                source.as_ptr().cast(),
                source
                    .len()
                    .try_into()
                    .expect("function source is too long"),
                c"function".as_ptr(),
                qjs::JS_EVAL_TYPE_GLOBAL as c_int,
            )
        };
        if unsafe { qjs::JS_IsException(function) } {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            tracked_value(global, function)
        }
    })
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectHasProperty(
    ctx: JSContextRef,
    object: JSObjectRef,
    property_name: JSStringRef,
) -> bool {
    let (Some(global), Some(object)) = (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
    else {
        return false;
    };
    let Some(atom) = crate::javascript::property_atom(global, property_name) else {
        free_pending_exception(global);
        return false;
    };
    // SAFETY: object and atom belong to this live context.
    let present = unsafe { qjs::JS_HasProperty(raw_context(global), object.raw, atom) };
    // SAFETY: atom was created above and is no longer needed.
    unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
    if present < 0 {
        // This JSC entry point has no exception out-parameter.
        free_pending_exception(global);
        false
    } else {
        present != 0
    }
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectDeleteProperty(
    ctx: JSContextRef,
    object: JSObjectRef,
    property_name: JSStringRef,
    exception: *mut JSValueRef,
) -> bool {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(object)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
        else {
            return false;
        };
        let Some(atom) = crate::javascript::property_atom(global, property_name) else {
            set_pending_exception(global, exception);
            return false;
        };
        // JS_DeleteProperty also invokes registered JSClass delete callbacks.
        let deleted = unsafe {
            qjs::JS_DeleteProperty(
                raw_context(global),
                object.raw,
                atom,
                qjs::JS_PROP_THROW as c_int,
            )
        };
        // SAFETY: atom was created above and is no longer needed.
        unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
        if deleted < 0 {
            set_pending_exception(global, exception);
            false
        } else {
            deleted != 0
        }
    })
}

/// # Safety
/// `object` must be null or a live object handle. `data` is opaque and borrowed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectSetPrivate(object: JSObjectRef, data: *mut c_void) -> bool {
    let Some(value) = (unsafe { value_ref(object) }) else {
        return false;
    };
    // SAFETY: only actual objects may carry JavaScriptCore private data.
    if unsafe { qjs::JS_VALUE_GET_TAG(value.raw) } != qjs::JS_TAG_OBJECT {
        return false;
    }
    let pointer = unsafe { qjs::JS_VALUE_GET_PTR(value.raw) };
    if pointer.is_null() {
        return false;
    }
    if crate::javascript_class::set_private_data(object, data) {
        return true;
    }
    let key = (value.context as usize, pointer as usize);
    // Remove any stale association before consulting the allocator again. A
    // null write to an object with no association must not create a WeakRef.
    if data.is_null()
        && ordinary_private_data(value).is_none()
        && PRIVATE_DATA.with(|private| !private.borrow().contains_key(&key))
    {
        return true;
    }
    let previous = PRIVATE_DATA.with(|private| {
        let mut private = private.borrow_mut();
        if data.is_null() {
            private.remove(&key)
        } else {
            let weak_ref = new_weak_ref(value.context, value.raw)?;
            private.insert(key, PrivateData { weak_ref, data })
        }
    });
    if let Some(previous) = previous {
        // Remove the old association before releasing its weak ref so re-entrant
        // lookups cannot observe stale private data.
        // SAFETY: the old association owned one WeakRef in this context.
        unsafe { qjs::JS_FreeValue(value.context, previous.weak_ref) };
    }
    true
}

/// # Safety
/// `object` must be null or a live object handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectGetPrivate(object: JSObjectRef) -> *mut c_void {
    let Some(value) = (unsafe { value_ref(object) }) else {
        return ptr::null_mut();
    };
    if crate::javascript_class::is_class_object(object) {
        return crate::javascript_class::private_data(object);
    }
    ordinary_private_data(value).unwrap_or(ptr::null_mut())
}
