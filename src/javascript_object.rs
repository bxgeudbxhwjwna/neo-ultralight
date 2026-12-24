//! JavaScriptCore object, property-key, and typed-array entry points.
use crate::ffi;
use crate::javascript::{
    JSContextRef, JSObjectRef, JSPropertyAttributes, JSStringRef, JSValueRef, NeoJSGlobalContext,
    NeoJSString, clear_exception_slot, context_ref, raw_context, set_pending_exception,
    tracked_value, value_ref,
};
use crate::javascript_class::JSClassRef;
use core::ffi::{c_int, c_uint};
use rquickjs::qjs;
use std::ptr;
use std::sync::Arc;

pub type JSPropertyNameArrayRef = *mut NeoJSPropertyNameArray;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JSTypedArrayType {
    Int8Array,
    Int16Array,
    Int32Array,
    Uint8Array,
    Uint8ClampedArray,
    Uint16Array,
    Uint32Array,
    Float32Array,
    Float64Array,
    ArrayBuffer,
    None,
    BigInt64Array,
    BigUint64Array,
}

pub struct NeoJSPropertyNameArray {
    names: Vec<JSStringRef>,
}

impl Drop for NeoJSPropertyNameArray {
    fn drop(&mut self) {
        for name in self.names.drain(..) {
            // SAFETY: each retained name belongs to this array.
            unsafe { crate::javascript::JSStringRelease(name) };
        }
    }
}

fn arguments(
    _global: &NeoJSGlobalContext,
    count: usize,
    arguments: *const JSValueRef,
) -> Option<Vec<qjs::JSValue>> {
    if count == 0 {
        return Some(Vec::new());
    }
    if arguments.is_null() || count > c_int::MAX as usize {
        return None;
    }
    // SAFETY: the caller supplies count live handles.
    unsafe { std::slice::from_raw_parts(arguments, count) }
        .iter()
        .map(|value| unsafe { value_ref(*value) }.map(|value| value.raw))
        .collect::<Option<_>>()
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectCallAsFunction(
    ctx: JSContextRef,
    object: JSObjectRef,
    this_object: JSObjectRef,
    argument_count: usize,
    args: *const JSValueRef,
    exception: *mut JSValueRef,
) -> JSValueRef {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(function)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
        else {
            return ptr::null_mut();
        };
        // JavaScriptCore permits a null receiver; QuickJS applies ordinary
        // function-call coercion when passed undefined.
        let this = unsafe { value_ref(this_object) }.map_or(qjs::JS_UNDEFINED, |this| this.raw);
        let Some(arguments) = arguments(global, argument_count, args) else {
            return ptr::null_mut();
        };
        let raw = unsafe {
            qjs::JS_Call(
                raw_context(global),
                function.raw,
                this,
                arguments.len() as c_int,
                arguments.as_ptr().cast_mut(),
            )
        };
        if unsafe { qjs::JS_IsException(raw) } {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            tracked_value(global, raw)
        }
    })
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectCallAsConstructor(
    ctx: JSContextRef,
    object: JSObjectRef,
    argument_count: usize,
    args: *const JSValueRef,
    exception: *mut JSValueRef,
) -> JSObjectRef {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(constructor)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
        else {
            return ptr::null_mut();
        };
        let Some(arguments) = arguments(global, argument_count, args) else {
            return ptr::null_mut();
        };
        let raw = unsafe {
            qjs::JS_CallConstructor(
                raw_context(global),
                constructor.raw,
                arguments.len() as c_int,
                arguments.as_ptr().cast_mut(),
            )
        };
        if unsafe { qjs::JS_IsException(raw) } {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            tracked_value(global, raw)
        }
    })
}

/// # Safety
/// `ctx` and `object` must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectIsFunction(ctx: JSContextRef, object: JSObjectRef) -> bool {
    let (Some(global), Some(object)) = (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
    else {
        return false;
    };
    unsafe { qjs::JS_IsFunction(raw_context(global), object.raw) }
}

/// # Safety
/// `ctx` and `object` must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectIsConstructor(ctx: JSContextRef, object: JSObjectRef) -> bool {
    let (Some(global), Some(object)) = (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
    else {
        return false;
    };
    unsafe { qjs::JS_IsConstructor(raw_context(global), object.raw) }
}

fn key_atom(global: &NeoJSGlobalContext, key: JSValueRef) -> Option<qjs::JSAtom> {
    let key = unsafe { value_ref(key) }?;
    let atom = unsafe { qjs::JS_ValueToAtom(raw_context(global), key.raw) };
    (atom != qjs::JS_ATOM_NULL).then_some(atom)
}

fn property_result(
    ctx: JSContextRef,
    object: JSObjectRef,
    atom: qjs::JSAtom,
    exception: *mut JSValueRef,
) -> JSValueRef {
    let Some(global) = (unsafe { context_ref(ctx) }) else {
        return ptr::null_mut();
    };
    let Some(object) = (unsafe { value_ref(object) }) else {
        unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
        return ptr::null_mut();
    };
    let value = unsafe { qjs::JS_GetProperty(raw_context(global), object.raw, atom) };
    unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
    if unsafe { qjs::JS_IsException(value) } {
        set_pending_exception(global, exception);
        ptr::null_mut()
    } else {
        tracked_value(global, value)
    }
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectGetPropertyForKey(
    ctx: JSContextRef,
    object: JSObjectRef,
    key: JSValueRef,
    exception: *mut JSValueRef,
) -> JSValueRef {
    ffi(|| {
        clear_exception_slot(exception);
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return ptr::null_mut();
        };
        let Some(atom) = key_atom(global, key) else {
            set_pending_exception(global, exception);
            return ptr::null_mut();
        };
        property_result(ctx, object, atom, exception)
    })
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectGetPropertyAtIndex(
    ctx: JSContextRef,
    object: JSObjectRef,
    index: c_uint,
    exception: *mut JSValueRef,
) -> JSValueRef {
    ffi(|| {
        clear_exception_slot(exception);
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return ptr::null_mut();
        };
        // SAFETY: index conversion borrows the live global context.
        let atom = unsafe { qjs::JS_NewAtomUInt32(raw_context(global), index) };
        property_result(ctx, object, atom, exception)
    })
}

fn set_property_atom(
    global: &NeoJSGlobalContext,
    object: qjs::JSValue,
    atom: qjs::JSAtom,
    value: qjs::JSValue,
    attributes: JSPropertyAttributes,
) -> c_int {
    let ctx = raw_context(global);
    // Preserve [[Set]] semantics. C attributes apply only when an own data
    // property was actually created, never after a consuming setter.
    let had_own = unsafe { qjs::JS_GetOwnProperty(ctx, ptr::null_mut(), object, atom) };
    if had_own < 0 {
        return -1;
    }
    let value = unsafe { qjs::JS_DupValue(ctx, value) };
    if unsafe { qjs::JS_SetProperty(ctx, object, atom, value) } < 0 {
        return -1;
    }
    if had_own > 0 {
        return 1;
    }
    let has_own = unsafe { qjs::JS_GetOwnProperty(ctx, ptr::null_mut(), object, atom) };
    if has_own <= 0 {
        return has_own.signum();
    }
    let mut flags = qjs::JS_PROP_HAS_WRITABLE as c_int
        | qjs::JS_PROP_HAS_ENUMERABLE as c_int
        | qjs::JS_PROP_HAS_CONFIGURABLE as c_int;
    if attributes & crate::javascript::JS_PROPERTY_ATTRIBUTE_READ_ONLY == 0 {
        flags |= qjs::JS_PROP_WRITABLE as c_int;
    }
    if attributes & crate::javascript::JS_PROPERTY_ATTRIBUTE_DONT_ENUM == 0 {
        flags |= qjs::JS_PROP_ENUMERABLE as c_int;
    }
    if attributes & crate::javascript::JS_PROPERTY_ATTRIBUTE_DONT_DELETE == 0 {
        flags |= qjs::JS_PROP_CONFIGURABLE as c_int;
    }
    unsafe {
        qjs::JS_DefineProperty(
            ctx,
            object,
            atom,
            // JS_SetProperty consumed its owned duplicate. JS_DefineProperty
            // borrows these values, so omit HAS_VALUE and keep the value stored
            // by [[Set]] instead of transferring the same reference twice.
            qjs::JS_UNDEFINED,
            qjs::JS_UNDEFINED,
            qjs::JS_UNDEFINED,
            flags,
        )
    }
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectSetPropertyForKey(
    ctx: JSContextRef,
    object: JSObjectRef,
    key: JSValueRef,
    value: JSValueRef,
    attributes: JSPropertyAttributes,
    exception: *mut JSValueRef,
) {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(object), Some(value)) = (
            unsafe { context_ref(ctx) },
            unsafe { value_ref(object) },
            unsafe { value_ref(value) },
        ) else {
            return;
        };
        let Some(atom) = key_atom(global, key) else {
            set_pending_exception(global, exception);
            return;
        };
        let result = set_property_atom(global, object.raw, atom, value.raw, attributes);
        unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
        if result < 0 {
            set_pending_exception(global, exception);
        }
    });
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectSetPropertyAtIndex(
    ctx: JSContextRef,
    object: JSObjectRef,
    index: c_uint,
    value: JSValueRef,
    exception: *mut JSValueRef,
) {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(object), Some(value)) = (
            unsafe { context_ref(ctx) },
            unsafe { value_ref(object) },
            unsafe { value_ref(value) },
        ) else {
            return;
        };
        // SAFETY: index conversion borrows the live global context.
        let atom = unsafe { qjs::JS_NewAtomUInt32(raw_context(global), index) };
        let result = set_property_atom(global, object.raw, atom, value.raw, 0);
        unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
        if result < 0 {
            set_pending_exception(global, exception);
        }
    });
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectHasPropertyForKey(
    ctx: JSContextRef,
    object: JSObjectRef,
    key: JSValueRef,
    exception: *mut JSValueRef,
) -> bool {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(object)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
        else {
            return false;
        };
        let Some(atom) = key_atom(global, key) else {
            set_pending_exception(global, exception);
            return false;
        };
        let result = unsafe { qjs::JS_HasProperty(raw_context(global), object.raw, atom) };
        unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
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
pub unsafe extern "C" fn JSObjectDeletePropertyForKey(
    ctx: JSContextRef,
    object: JSObjectRef,
    key: JSValueRef,
    exception: *mut JSValueRef,
) -> bool {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(object)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
        else {
            return false;
        };
        let Some(atom) = key_atom(global, key) else {
            set_pending_exception(global, exception);
            return false;
        };
        let result = unsafe {
            qjs::JS_DeleteProperty(
                raw_context(global),
                object.raw,
                atom,
                qjs::JS_PROP_THROW as c_int,
            )
        };
        unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
        if result < 0 {
            set_pending_exception(global, exception);
            false
        } else {
            result != 0
        }
    })
}

/// # Safety
/// All handles must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsObjectOfClass(
    _ctx: JSContextRef,
    value: JSValueRef,
    js_class: JSClassRef,
) -> bool {
    crate::javascript_class::object_is_of_class(value, js_class)
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectGetPrototype(
    ctx: JSContextRef,
    object: JSObjectRef,
) -> JSValueRef {
    ffi(|| {
        let (Some(global), Some(object)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
        else {
            return ptr::null_mut();
        };
        let value = unsafe { qjs::JS_GetPrototype(raw_context(global), object.raw) };
        if unsafe { qjs::JS_IsException(value) } {
            crate::javascript::free_pending_exception(global);
            ptr::null_mut()
        } else {
            tracked_value(global, value)
        }
    })
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectSetPrototype(
    ctx: JSContextRef,
    object: JSObjectRef,
    value: JSValueRef,
) {
    if let (Some(global), Some(object), Some(value)) = (
        unsafe { context_ref(ctx) },
        unsafe { value_ref(object) },
        unsafe { value_ref(value) },
    ) {
        if unsafe { qjs::JS_SetPrototype(raw_context(global), object.raw, value.raw) } < 0 {
            crate::javascript::free_pending_exception(global);
        }
    }
}

struct PropertyEnums {
    ctx: *mut qjs::JSContext,
    entries: *mut qjs::JSPropertyEnum,
    length: u32,
}

impl Drop for PropertyEnums {
    fn drop(&mut self) {
        // SAFETY: entries were returned by JS_GetOwnPropertyNames in this context.
        unsafe { qjs::JS_FreePropertyEnum(self.ctx, self.entries, self.length) };
    }
}

/// # Safety
/// `ctx` and `object` must be live and compatible. Release the returned array.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectCopyPropertyNames(
    ctx: JSContextRef,
    object: JSObjectRef,
) -> JSPropertyNameArrayRef {
    ffi(|| {
        let (Some(global), Some(object)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
        else {
            return ptr::null_mut();
        };
        let raw_ctx = raw_context(global);
        let mut entries = ptr::null_mut();
        let mut length = 0;
        if unsafe {
            qjs::JS_GetOwnPropertyNames(
                raw_ctx,
                &mut entries,
                &mut length,
                object.raw,
                (qjs::JS_GPN_STRING_MASK | qjs::JS_GPN_ENUM_ONLY) as c_int,
            )
        } < 0
        {
            crate::javascript::free_pending_exception(global);
            return ptr::null_mut();
        }
        let enums = PropertyEnums {
            ctx: raw_ctx,
            entries,
            length,
        };
        if length != 0 && enums.entries.is_null() {
            return ptr::null_mut();
        }
        let mut names = Vec::with_capacity(length as usize);
        for entry in if length == 0 {
            &[]
        } else {
            // SAFETY: a non-empty successful enumeration supplies this many entries.
            unsafe { std::slice::from_raw_parts(enums.entries, length as usize) }
        } {
            let value = unsafe { qjs::JS_AtomToValue(raw_ctx, entry.atom) };
            let mut utf16_length = 0;
            let chars = unsafe { qjs::JS_ToCStringLenUTF16(raw_ctx, &mut utf16_length, value) };
            unsafe { qjs::JS_FreeValue(raw_ctx, value) };
            if chars.is_null() {
                crate::javascript::free_pending_exception(global);
                return ptr::null_mut();
            }
            let name = Arc::into_raw(Arc::new(NeoJSString::from_utf16(unsafe {
                std::slice::from_raw_parts(chars, utf16_length as usize)
            })))
            .cast_mut();
            unsafe { qjs::JS_FreeCStringUTF16(raw_ctx, chars) };
            names.push(name);
        }
        Box::into_raw(Box::new(NeoJSPropertyNameArray { names }))
    })
}

/// # Safety
/// `array` must be null or a live property-name array.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSPropertyNameArrayGetCount(array: JSPropertyNameArrayRef) -> usize {
    unsafe { array.as_ref() }.map_or(0, |array| array.names.len())
}

/// # Safety
/// `array` must be live. The returned name is borrowed from the array.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSPropertyNameArrayGetNameAtIndex(
    array: JSPropertyNameArrayRef,
    index: usize,
) -> JSStringRef {
    unsafe { array.as_ref() }
        .and_then(|array| array.names.get(index).copied())
        .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `array` is consumed and must not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSPropertyNameArrayRelease(array: JSPropertyNameArrayRef) {
    if !array.is_null() {
        // SAFETY: the caller transfers the unique array allocation.
        drop(unsafe { Box::from_raw(array) });
    }
}

/// # Safety
/// `ctx` and `value` must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueGetTypedArrayType(
    _ctx: JSContextRef,
    value: JSValueRef,
    exception: *mut JSValueRef,
) -> JSTypedArrayType {
    clear_exception_slot(exception);
    let Some(value) = (unsafe { value_ref(value) }) else {
        return JSTypedArrayType::None;
    };
    if unsafe { qjs::JS_IsArrayBuffer(value.raw) } {
        return JSTypedArrayType::ArrayBuffer;
    }
    match unsafe { qjs::JS_GetTypedArrayType(value.raw) } as c_uint {
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_INT8 => JSTypedArrayType::Int8Array,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_INT16 => JSTypedArrayType::Int16Array,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_INT32 => JSTypedArrayType::Int32Array,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_UINT8 => JSTypedArrayType::Uint8Array,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_UINT8C => JSTypedArrayType::Uint8ClampedArray,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_UINT16 => JSTypedArrayType::Uint16Array,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_UINT32 => JSTypedArrayType::Uint32Array,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_FLOAT32 => JSTypedArrayType::Float32Array,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_FLOAT64 => JSTypedArrayType::Float64Array,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_BIG_INT64 => JSTypedArrayType::BigInt64Array,
        qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_BIG_UINT64 => JSTypedArrayType::BigUint64Array,
        _ => JSTypedArrayType::None,
    }
}
