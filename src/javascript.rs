//! QuickJS-backed implementation of the JavaScriptCore C ABI used by Ultralight.
//!
//! Groups and strings are reference counted. Values returned to C are owned by
//! their global context because this ABI has no JSValueRelease operation.
//! Callback arguments and callback return values are borrowed.
use crate::ffi;
use core::ffi::{c_char, c_void};
use rquickjs::function::{IntoJsFunc, ParamRequirement, Params};
use rquickjs::{Context, Error, Function, Runtime, Value, qjs};
use std::cell::RefCell;
use std::ffi::CStr;
use std::ptr;
use std::sync::Arc;

pub type JSStringRef = *mut NeoJSString;
pub type JSContextGroupRef = *mut NeoJSContextGroup;
pub type JSContextRef = *mut NeoJSGlobalContext;
pub type JSGlobalContextRef = JSContextRef;
pub type JSValueRef = *mut NeoJSValue;
pub type JSObjectRef = JSValueRef;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JSType {
    Undefined,
    Null,
    Boolean,
    Number,
    String,
    Object,
    Symbol,
    BigInt,
}

pub type JSPropertyAttributes = core::ffi::c_uint;
pub const JS_PROPERTY_ATTRIBUTE_NONE: JSPropertyAttributes = 0;
pub const JS_PROPERTY_ATTRIBUTE_READ_ONLY: JSPropertyAttributes = 1 << 1;
pub const JS_PROPERTY_ATTRIBUTE_DONT_ENUM: JSPropertyAttributes = 1 << 2;
pub const JS_PROPERTY_ATTRIBUTE_DONT_DELETE: JSPropertyAttributes = 1 << 3;

pub type JSObjectCallAsFunctionCallback = Option<
    unsafe extern "C" fn(
        ctx: JSContextRef,
        function: JSObjectRef,
        this_object: JSObjectRef,
        argument_count: usize,
        arguments: *const JSValueRef,
        exception: *mut JSValueRef,
    ) -> JSValueRef,
>;

pub struct NeoJSString {
    // Exactly one trailing NUL, excluded from the logical UTF-8 contents.
    bytes: Vec<u8>,
    // JNI uses JavaScriptCore's UTF-16 API, including unpaired surrogates.
    utf16: Vec<u16>,
}

impl NeoJSString {
    pub(crate) fn new(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let utf16 = text.encode_utf16().collect();
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        Self { bytes, utf16 }
    }

    pub(crate) fn from_utf16(chars: &[u16]) -> Self {
        let text = String::from_utf16_lossy(chars);
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        Self {
            bytes,
            utf16: chars.to_vec(),
        }
    }

    pub(crate) fn utf16(&self) -> &[u16] {
        &self.utf16
    }

    fn contents(&self) -> &[u8] {
        &self.bytes[..self.bytes.len() - 1]
    }

    pub(crate) fn text(&self) -> &str {
        // SAFETY: construction normalizes input to valid UTF-8.
        unsafe { std::str::from_utf8_unchecked(self.contents()) }
    }
}

pub struct NeoJSContextGroup {
    runtime: Runtime,
}

pub struct NeoJSGlobalContext {
    pub(crate) context: Context,
    // Kept alive independently of the caller's group reference.
    group: Arc<NeoJSContextGroup>,
    // Stable Box allocations are exposed to C. Their QuickJS references are
    // released in Drop before Context and Runtime are destroyed.
    pub(crate) values: RefCell<Vec<Box<NeoJSValue>>>,
    // JSGlobalContext names are owned independently of the caller's JSStringRef.
    name: Option<Arc<NeoJSString>>,
}

pub struct NeoJSValue {
    pub(crate) raw: qjs::JSValue,
    // APIs such as JSObjectGetPrivate do not receive a context. Retain the
    // owning raw context so object side tables never search another runtime.
    pub(crate) context: *mut qjs::JSContext,
    // The values table owns one QuickJS reference independently of Protect.
    // JNI wraps getters with Protect and releases that ownership in its Java
    // collector. Keep the Box address stable even after the last Unprotect.
    pub(crate) protect_count: usize,
}

impl Drop for NeoJSGlobalContext {
    fn drop(&mut self) {
        crate::javascript_class::clear_class_data(self);
        crate::javascript_java::clear_private_data(self);
        let ctx = self.context.as_raw().as_ptr();
        // Do not hold the RefCell borrow across JS_FreeValue: a class finalizer
        // may re-enter this API and track temporary values for its own use.
        let values = std::mem::take(self.values.get_mut());
        for value in values {
            // SAFETY: each table entry owns one reference in this live context.
            unsafe { qjs::JS_FreeValue(ctx, value.raw) };
        }
        // Class finalizers may have tracked temporaries. Clear those before the
        // QuickJS context is destroyed; their finalizers have already run.
        for value in std::mem::take(self.values.get_mut()) {
            unsafe { qjs::JS_FreeValue(ctx, value.raw) };
        }
    }
}

pub(crate) unsafe fn context_ref<'a>(ctx: JSContextRef) -> Option<&'a NeoJSGlobalContext> {
    // SAFETY: C callers must supply a live context; null is handled.
    unsafe { ctx.as_ref() }
}

/// Run a callback with a context retained against reentrant View navigation.
pub(crate) fn with_context<R>(
    ctx: JSContextRef,
    callback: impl FnOnce(&NeoJSGlobalContext) -> R,
) -> Option<R> {
    // SAFETY: the caller owns a live context. This additional reference is
    // released after the QuickJS call and all values it returned are gone.
    let global = unsafe {
        ctx.as_ref()?;
        Arc::increment_strong_count(ctx);
        Arc::from_raw(ctx)
    };
    Some(callback(&global))
}

pub(crate) unsafe fn value_ref<'a>(value: JSValueRef) -> Option<&'a NeoJSValue> {
    // SAFETY: C callers must supply a live value; null is handled.
    unsafe { value.as_ref() }
}

pub(crate) fn raw_context(global: &NeoJSGlobalContext) -> *mut qjs::JSContext {
    global.context.as_raw().as_ptr()
}

/// Take ownership of one QuickJS value reference.
pub(crate) fn tracked_value(global: &NeoJSGlobalContext, raw: qjs::JSValue) -> JSValueRef {
    let mut value = Box::new(NeoJSValue {
        raw,
        context: raw_context(global),
        protect_count: 0,
    });
    let pointer = &mut *value as JSValueRef;
    global.values.borrow_mut().push(value);
    pointer
}

/// Track a new reference while the original owner remains responsible for `raw`.
fn tracked_dup(global: &NeoJSGlobalContext, raw: qjs::JSValue) -> JSValueRef {
    // SAFETY: raw is a live value in this context; DupValue returns a new ref.
    let raw = unsafe { qjs::JS_DupValue(raw_context(global), raw) };
    tracked_value(global, raw)
}

pub(crate) fn free_pending_exception(global: &NeoJSGlobalContext) {
    let ctx = raw_context(global);
    // SAFETY: consumes the pending exception's owned reference.
    let raw = unsafe { qjs::JS_GetException(ctx) };
    // SAFETY: the reference came from JS_GetException in this context.
    unsafe { qjs::JS_FreeValue(ctx, raw) };
}

pub(crate) fn set_pending_exception(global: &NeoJSGlobalContext, exception: *mut JSValueRef) {
    if exception.is_null() {
        free_pending_exception(global);
        return;
    }
    let ctx = raw_context(global);
    // SAFETY: consumes the pending exception and transfers its reference to the
    // context-owned value table; the exception slot is writable by contract.
    let raw = unsafe { qjs::JS_GetException(ctx) };
    unsafe { *exception = tracked_value(global, raw) };
}

pub(crate) fn clear_exception_slot(exception: *mut JSValueRef) {
    if !exception.is_null() {
        // SAFETY: caller supplies a writable exception slot.
        unsafe { *exception = ptr::null_mut() };
    }
}

pub(crate) fn c_string<'a>(string: JSStringRef) -> Option<&'a NeoJSString> {
    // SAFETY: C callers must supply a live string; null is handled.
    unsafe { string.as_ref() }
}

fn quick_error(global: &NeoJSGlobalContext) -> String {
    let ctx = raw_context(global);
    // SAFETY: obtains ownership of the pending exception.
    let exception = unsafe { qjs::JS_GetException(ctx) };
    // SAFETY: exception is an owned value in this context.
    let string = unsafe { qjs::JS_ToString(ctx, exception) };
    if unsafe { qjs::JS_IsException(string) } {
        unsafe { qjs::JS_FreeValue(ctx, exception) };
        return "JavaScript exception".to_owned();
    }
    let mut length = 0;
    // SAFETY: string is a live JS string and length points to writable storage.
    let buffer = unsafe { qjs::JS_ToCStringLen(ctx, &mut length, string) };
    let result = if buffer.is_null() {
        "JavaScript exception".to_owned()
    } else {
        // SAFETY: QuickJS returns a buffer valid for length bytes until freed.
        let bytes = unsafe { std::slice::from_raw_parts(buffer.cast::<u8>(), length) };
        String::from_utf8_lossy(bytes).into_owned()
    };
    if !buffer.is_null() {
        // SAFETY: buffer was returned by JS_ToCStringLen in this context.
        unsafe { qjs::JS_FreeCString(ctx, buffer) };
    }
    // SAFETY: both are owned values returned in this context.
    unsafe {
        qjs::JS_FreeValue(ctx, string);
        qjs::JS_FreeValue(ctx, exception);
    }
    result
}

fn eval_raw(global: &NeoJSGlobalContext, source: &str, this: qjs::JSValue) -> qjs::JSValue {
    let ctx = raw_context(global);
    let mut source = source.as_bytes().to_vec();
    let length = source.len();
    source.push(0);
    // SAFETY: source is NUL-terminated, this belongs to ctx, and QuickJS does
    // not retain or take ownership of either argument.
    unsafe {
        qjs::JS_EvalThis(
            ctx,
            this,
            source.as_ptr().cast(),
            length.try_into().expect("script is too long"),
            c"eval_script".as_ptr(),
            qjs::JS_EVAL_TYPE_GLOBAL as core::ffi::c_int,
        )
    }
}

fn value_to_string(global: &NeoJSGlobalContext, value: &NeoJSValue) -> Result<String, String> {
    let ctx = raw_context(global);
    // SAFETY: value belongs to this context and the result is owned here.
    let string = unsafe { qjs::JS_ToString(ctx, value.raw) };
    if unsafe { qjs::JS_IsException(string) } {
        return Err(quick_error(global));
    }
    let mut length = 0;
    // SAFETY: string is live and length points to writable storage.
    let buffer = unsafe { qjs::JS_ToCStringLen(ctx, &mut length, string) };
    let result = if buffer.is_null() {
        Err(quick_error(global))
    } else {
        // SAFETY: buffer is valid for length bytes until JS_FreeCString.
        let bytes = unsafe { std::slice::from_raw_parts(buffer.cast::<u8>(), length) };
        Ok(String::from_utf8_lossy(bytes).into_owned())
    };
    if !buffer.is_null() {
        // SAFETY: buffer belongs to this context.
        unsafe { qjs::JS_FreeCString(ctx, buffer) };
    }
    // SAFETY: string is an owned value in this context.
    unsafe { qjs::JS_FreeValue(ctx, string) };
    result
}

/// Create a fresh independent JavaScript context. Release it with
/// `JSGlobalContextRelease`; its retained group is released automatically.
pub fn create_context() -> *mut c_void {
    ffi(|| {
        let group = JSContextGroupCreate();
        let context = unsafe { JSGlobalContextCreateInGroup(group, ptr::null_mut()) };
        unsafe { JSContextGroupRelease(group) };
        context.cast()
    })
}

/// Evaluate classic page scripts with one CPU budget and without coercing their results.
#[cfg(all(feature = "html", any(feature = "http", feature = "https")))]
pub(crate) fn run_page_scripts(
    ctx: *mut c_void,
    scripts: Vec<String>,
    mut is_current: impl FnMut() -> bool,
) {
    use std::time::{Duration, Instant};

    unsafe extern "C" fn interrupt(_: *mut qjs::JSContext, user: *mut c_void) -> std::ffi::c_int {
        // SAFETY: The deadline lives until ResetInterrupt removes the callback.
        i32::from(Instant::now() >= unsafe { *user.cast::<Instant>() })
    }
    struct ResetInterrupt(*mut qjs::JSRuntime);
    impl Drop for ResetInterrupt {
        fn drop(&mut self) {
            // SAFETY: The retained context keeps this private runtime alive.
            unsafe { qjs::JS_SetInterruptHandler(self.0, None, ptr::null_mut()) };
        }
    }
    let ctx = ctx.cast::<NeoJSGlobalContext>();
    if ctx.is_null() { return; }
    // SAFETY: Retain the live View context before executing any host callbacks.
    // This owned reference also outlives the interrupt handler guard below.
    let global = unsafe {
        Arc::increment_strong_count(ctx);
        Arc::from_raw(ctx)
    };
    let raw_ctx = raw_context(&global);
    let mut deadline = Instant::now() + Duration::from_secs(2);
    // SAFETY: This runtime belongs to the retained page context. The handler is
    // removed before the stack deadline and the retained context are dropped.
    let _reset = unsafe {
        let runtime = qjs::JS_GetRuntime(raw_ctx);
        qjs::JS_SetInterruptHandler(runtime, Some(interrupt), (&mut deadline as *mut Instant).cast());
        ResetInterrupt(runtime)
    };
    for script in scripts {
        if !is_current() || Instant::now() >= deadline { break; }
        let result = eval_raw(&global, &script, qjs::JS_UNDEFINED);
        // SAFETY: The evaluation result and any pending exception belong to raw_ctx.
        unsafe {
            if qjs::JS_IsException(result) {
                qjs::JS_FreeValue(raw_ctx, qjs::JS_GetException(raw_ctx));
            } else {
                qjs::JS_FreeValue(raw_ctx, result);
            }
        }
    }
}

/// Evaluate source and return the JavaScript string coercion of its result.
pub fn eval_string(ctx: *mut c_void, script: &str) -> Result<String, String> {
    let ctx = ctx.cast::<NeoJSGlobalContext>();
    if ctx.is_null() {
        return Err("null JavaScript context".to_owned());
    }
    // SAFETY: The caller supplies a live context. Retain it across host callbacks
    // which may navigate the View and release its reference.
    let owned = unsafe {
        Arc::increment_strong_count(ctx);
        Arc::from_raw(ctx)
    };
    let global = &*owned;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let raw = eval_raw(global, script, qjs::JS_UNDEFINED);
        if unsafe { qjs::JS_IsException(raw) } {
            return Err(quick_error(global));
        }
        // The tracked value owns raw and is reclaimed with the context.
        let result = value_to_string(
            global,
            &NeoJSValue {
                raw,
                context: raw_context(global),
                protect_count: 0,
            },
        );
        unsafe { qjs::JS_FreeValue(raw_context(global), raw) };
        result
    }))
    .map_err(|_| "panic while evaluating JavaScript".to_owned())?
}

/// # Safety
/// `string` must be NUL-terminated when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringCreateWithUTF8CString(string: *const c_char) -> JSStringRef {
    ffi(|| {
        if string.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: guaranteed by this function's contract.
        let bytes = unsafe { CStr::from_ptr(string) }.to_bytes();
        Arc::into_raw(Arc::new(NeoJSString::new(bytes))).cast_mut()
    })
}

/// # Safety
/// `string` must be live; the returned reference must be released separately.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringRetain(string: JSStringRef) -> JSStringRef {
    if !string.is_null() {
        // SAFETY: the pointer came from Arc::into_raw and remains live.
        unsafe { Arc::increment_strong_count(string) };
    }
    string
}

/// # Safety
/// `string` must be a live retained string and is consumed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringRelease(string: JSStringRef) {
    if !string.is_null() {
        // SAFETY: consumes one strong reference from Arc::into_raw/retain.
        unsafe { Arc::decrement_strong_count(string) };
    }
}

/// # Safety
/// `string` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringGetMaximumUTF8CStringSize(string: JSStringRef) -> usize {
    // JavaScriptCore specifies three bytes per UTF-16 code unit plus NUL. This
    // also covers QuickJS's three-byte encoding of lone surrogates.
    c_string(string).map_or(0, |string| {
        string
            .text()
            .encode_utf16()
            .count()
            .saturating_mul(3)
            .saturating_add(1)
    })
}

/// # Safety
/// `string` must be live and `buffer` writable for `buffer_size` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringGetUTF8CString(
    string: JSStringRef,
    buffer: *mut c_char,
    buffer_size: usize,
) -> usize {
    ffi(|| {
        let Some(string) = c_string(string) else {
            return 0;
        };
        if buffer.is_null() || buffer_size == 0 {
            return 0;
        }
        let source = string.contents();
        // SAFETY: caller guarantees a writable buffer of buffer_size bytes.
        let destination =
            unsafe { std::slice::from_raw_parts_mut(buffer.cast::<u8>(), buffer_size) };
        let copied = source.len().min(buffer_size - 1);
        destination[..copied].copy_from_slice(&source[..copied]);
        destination[copied] = 0;
        copied + 1
    })
}

/// # Safety
/// Both strings must be live. Comparison preserves the exact UTF-16 sequence.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringIsEqual(a: JSStringRef, b: JSStringRef) -> bool {
    match (c_string(a), c_string(b)) {
        (Some(a), Some(b)) => a.utf16() == b.utf16(),
        _ => false,
    }
}

/// # Safety
/// `a` must be live and `b` must be a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSStringIsEqualToUTF8CString(a: JSStringRef, b: *const c_char) -> bool {
    if b.is_null() {
        return false;
    }
    let Some(a) = c_string(a) else {
        return false;
    };
    // SAFETY: guaranteed by this function's C string contract.
    let b = NeoJSString::new(unsafe { CStr::from_ptr(b) }.to_bytes());
    a.utf16() == b.utf16()
}

#[unsafe(no_mangle)]
pub extern "C" fn JSContextGroupCreate() -> JSContextGroupRef {
    ffi(|| {
        Runtime::new().map_or(ptr::null_mut(), |runtime| {
            Arc::into_raw(Arc::new(NeoJSContextGroup { runtime })).cast_mut()
        })
    })
}

/// # Safety
/// `group` must be live; the returned reference must be released separately.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSContextGroupRetain(group: JSContextGroupRef) -> JSContextGroupRef {
    if !group.is_null() {
        // SAFETY: the pointer came from Arc::into_raw and remains live.
        unsafe { Arc::increment_strong_count(group) };
    }
    group
}

/// # Safety
/// `group` must be a live retained group and is consumed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSContextGroupRelease(group: JSContextGroupRef) {
    if !group.is_null() {
        // SAFETY: consumes one strong reference from Arc::into_raw/retain.
        unsafe { Arc::decrement_strong_count(group) };
    }
}

/// # Safety
/// `group` must be live. `global_object_class` is null or a live class.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSGlobalContextCreateInGroup(
    group: JSContextGroupRef,
    global_object_class: crate::javascript_class::JSClassRef,
) -> JSGlobalContextRef {
    ffi(|| {
        // SAFETY: guaranteed by this function's contract.
        let Some(group_ref) = (unsafe { group.as_ref() }) else {
            return ptr::null_mut();
        };
        let Ok(context) = Context::full(&group_ref.runtime) else {
            return ptr::null_mut();
        };
        // Clone from the borrowed raw reference without consuming the caller's
        // strong reference.
        unsafe { Arc::increment_strong_count(group) };
        // SAFETY: the increment above supplies the reference for this Arc.
        let group = unsafe { Arc::from_raw(group) };
        let ctx = Arc::into_raw(Arc::new(NeoJSGlobalContext {
            context,
            group,
            values: RefCell::new(Vec::new()),
            name: None,
        }))
        .cast_mut();
        if !unsafe { crate::javascript_class::install_global_class(ctx, global_object_class) } {
            unsafe { JSGlobalContextRelease(ctx) };
            return ptr::null_mut();
        }
        ctx
    })
}

/// # Safety
/// `ctx` must be a live retained global context and is consumed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSGlobalContextRelease(ctx: JSGlobalContextRef) {
    if !ctx.is_null() {
        // SAFETY: consumes one Arc reference. The final drop releases all
        // values before Context and the retained group are dropped.
        unsafe { Arc::decrement_strong_count(ctx) };
    }
}

/// # Safety
/// `ctx` must be live. The returned name must be released with JSStringRelease.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSGlobalContextCopyName(ctx: JSGlobalContextRef) -> JSStringRef {
    ffi(|| {
        unsafe { ctx.as_ref() }.map_or(ptr::null_mut(), |global| {
            global.name.as_ref().map_or(ptr::null_mut(), |name| {
                Arc::into_raw(Arc::new(NeoJSString::from_utf16(name.utf16()))).cast_mut()
            })
        })
    })
}

/// # Safety
/// `ctx` must be live; `name` must be null or a live string and is copied.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSGlobalContextSetName(ctx: JSGlobalContextRef, name: JSStringRef) {
    if let Some(global) = unsafe { ctx.as_mut() } {
        global.name =
            unsafe { name.as_ref() }.map(|name| Arc::new(NeoJSString::from_utf16(name.utf16())));
    }
}

/// # Safety
/// `ctx` must be live. The result is borrowed and must not be released.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSContextGetGlobalContext(ctx: JSContextRef) -> JSGlobalContextRef {
    ctx
}

/// # Safety
/// `ctx` must be live. The result is borrowed and must not be released.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSContextGetGroup(ctx: JSContextRef) -> JSContextGroupRef {
    unsafe { context_ref(ctx) }.map_or(ptr::null_mut(), |ctx| Arc::as_ptr(&ctx.group).cast_mut())
}

/// # Safety
/// `ctx` must be live. The returned object belongs to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSContextGetGlobalObject(ctx: JSContextRef) -> JSObjectRef {
    ffi(|| {
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return ptr::null_mut();
        };
        // SAFETY: returns an owned object reference in this context.
        let raw = unsafe { qjs::JS_GetGlobalObject(raw_context(global)) };
        tracked_value(global, raw)
    })
}

/// # Safety
/// All handles must be live and belong to `ctx`. `url` and line number are
/// advisory and currently ignored. The returned value belongs to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSEvaluateScript(
    ctx: JSContextRef,
    script: JSStringRef,
    this_object: JSObjectRef,
    _url: JSStringRef,
    _starting_line_number: core::ffi::c_int,
    exception: *mut JSValueRef,
) -> JSValueRef {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(script)) = (unsafe { context_ref(ctx) }, c_string(script)) else {
            return ptr::null_mut();
        };
        let this = unsafe { value_ref(this_object) }.map_or(qjs::JS_UNDEFINED, |value| value.raw);
        let raw = eval_raw(global, script.text(), this);
        if unsafe { qjs::JS_IsException(raw) } {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            tracked_value(global, raw)
        }
    })
}

/// # Safety
/// `ctx` and `value` must be live and belong to the same context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsUndefined(_ctx: JSContextRef, value: JSValueRef) -> bool {
    unsafe { value_ref(value) }.is_some_and(|value| unsafe { qjs::JS_IsUndefined(value.raw) })
}

/// # Safety
/// `ctx` and `value` must be live and belong to the same context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsNull(_ctx: JSContextRef, value: JSValueRef) -> bool {
    unsafe { value_ref(value) }.is_some_and(|value| unsafe { qjs::JS_IsNull(value.raw) })
}

/// # Safety
/// `ctx` and `value` must be live and belong to the same context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsBoolean(_ctx: JSContextRef, value: JSValueRef) -> bool {
    unsafe { value_ref(value) }.is_some_and(|value| unsafe { qjs::JS_IsBool(value.raw) })
}

/// # Safety
/// `ctx` and `value` must be live and belong to the same context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsNumber(_ctx: JSContextRef, value: JSValueRef) -> bool {
    unsafe { value_ref(value) }.is_some_and(|value| unsafe { qjs::JS_IsNumber(value.raw) })
}

/// # Safety
/// `ctx` and `value` must be live and belong to the same context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsString(_ctx: JSContextRef, value: JSValueRef) -> bool {
    unsafe { value_ref(value) }.is_some_and(|value| unsafe { qjs::JS_IsString(value.raw) })
}

/// # Safety
/// `ctx` and `value` must be live and belong to the same context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueIsObject(_ctx: JSContextRef, value: JSValueRef) -> bool {
    unsafe { value_ref(value) }
        .is_some_and(|value| unsafe { qjs::JS_VALUE_GET_TAG(value.raw) == qjs::JS_TAG_OBJECT })
}

/// # Safety
/// `ctx` and `value` must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueToNumber(
    ctx: JSContextRef,
    value: JSValueRef,
    exception: *mut JSValueRef,
) -> f64 {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(value)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(value) })
        else {
            return f64::NAN;
        };
        let mut result = f64::NAN;
        // SAFETY: result is writable and value belongs to this context.
        if unsafe { qjs::JS_ToFloat64(raw_context(global), &mut result, value.raw) } < 0 {
            set_pending_exception(global, exception);
            f64::NAN
        } else {
            result
        }
    })
}

/// # Safety
/// `ctx` and `value` must be live and compatible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueToBoolean(ctx: JSContextRef, value: JSValueRef) -> bool {
    let (Some(global), Some(value)) = (unsafe { context_ref(ctx) }, unsafe { value_ref(value) })
    else {
        return false;
    };
    // SAFETY: value belongs to this context. A conversion exception is consumed.
    let result = unsafe { qjs::JS_ToBool(raw_context(global), value.raw) };
    if result < 0 {
        free_pending_exception(global);
        false
    } else {
        result != 0
    }
}

/// # Safety
/// `ctx` and `value` must be live. The returned string is owned by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueToStringCopy(
    ctx: JSContextRef,
    value: JSValueRef,
    exception: *mut JSValueRef,
) -> JSStringRef {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(value)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(value) })
        else {
            return ptr::null_mut();
        };
        let ctx = raw_context(global);
        // SAFETY: value belongs to ctx; the returned string is owned here.
        let string = unsafe { qjs::JS_ToString(ctx, value.raw) };
        if unsafe { qjs::JS_IsException(string) } {
            set_pending_exception(global, exception);
            return ptr::null_mut();
        }
        let mut length = 0;
        // SAFETY: the returned UTF-16 buffer preserves lone surrogates.
        let buffer = unsafe { qjs::JS_ToCStringLenUTF16(ctx, &mut length, string) };
        let result = if buffer.is_null() {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            // SAFETY: buffer is valid for length UTF-16 code units until freed.
            let chars = unsafe {
                std::slice::from_raw_parts(
                    buffer,
                    length
                        .try_into()
                        .expect("string is too long for this platform"),
                )
            };
            Arc::into_raw(Arc::new(NeoJSString::from_utf16(chars))).cast_mut()
        };
        if !buffer.is_null() {
            // SAFETY: buffer was returned by JS_ToCStringLenUTF16 in this context.
            unsafe { qjs::JS_FreeCStringUTF16(ctx, buffer) };
        }
        // SAFETY: string is an owned value in this context.
        unsafe { qjs::JS_FreeValue(ctx, string) };
        result
    })
}

/// # Safety
/// `ctx` and `value` must be live. The returned object belongs to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSValueToObject(
    ctx: JSContextRef,
    value: JSValueRef,
    exception: *mut JSValueRef,
) -> JSObjectRef {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(value)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(value) })
        else {
            return ptr::null_mut();
        };
        // SAFETY: value belongs to ctx and JS_ToObject returns an owned value.
        let object = unsafe { qjs::JS_ToObject(raw_context(global), value.raw) };
        if unsafe { qjs::JS_IsException(object) } {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            tracked_value(global, object)
        }
    })
}

pub(crate) fn property_atom(global: &NeoJSGlobalContext, name: JSStringRef) -> Option<qjs::JSAtom> {
    let name = c_string(name)?;
    // SAFETY: preserve the exact UTF-16 name, including lone surrogates, when
    // converting it to a QuickJS property key. The intermediate value is freed.
    let raw_ctx = raw_context(global);
    let string = unsafe {
        qjs::JS_NewStringUTF16(
            raw_ctx,
            name.utf16().as_ptr(),
            name.utf16()
                .len()
                .try_into()
                .expect("property name is too long"),
        )
    };
    if unsafe { qjs::JS_IsException(string) } {
        return None;
    }
    // SAFETY: string is an owned value in this context.
    let atom = unsafe { qjs::JS_ValueToAtom(raw_ctx, string) };
    unsafe { qjs::JS_FreeValue(raw_ctx, string) };
    (atom != qjs::JS_ATOM_NULL).then_some(atom)
}

/// # Safety
/// All handles must be live and belong to `ctx`; the result belongs to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectGetProperty(
    ctx: JSContextRef,
    object: JSObjectRef,
    property_name: JSStringRef,
    exception: *mut JSValueRef,
) -> JSValueRef {
    ffi(|| {
        clear_exception_slot(exception);
        let (Some(global), Some(object)) =
            (unsafe { context_ref(ctx) }, unsafe { value_ref(object) })
        else {
            return ptr::null_mut();
        };
        let Some(atom) = property_atom(global, property_name) else {
            set_pending_exception(global, exception);
            return ptr::null_mut();
        };
        // SAFETY: atom and object belong to this context; result is owned here.
        let value = unsafe { qjs::JS_GetProperty(raw_context(global), object.raw, atom) };
        // SAFETY: atom was created in this context and is no longer needed.
        unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
        if unsafe { qjs::JS_IsException(value) } {
            set_pending_exception(global, exception);
            ptr::null_mut()
        } else {
            tracked_value(global, value)
        }
    })
}

/// # Safety
/// All handles must be live and belong to `ctx`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectSetProperty(
    ctx: JSContextRef,
    object: JSObjectRef,
    property_name: JSStringRef,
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
        let Some(atom) = property_atom(global, property_name) else {
            set_pending_exception(global, exception);
            return;
        };
        // Use ordinary [[Set]] so registered JSClass setters run just as they
        // do for a JavaScript assignment. Apply C API attributes below only
        // when this call defines a new own data property.
        let raw_ctx = raw_context(global);
        let had_own = unsafe { qjs::JS_GetOwnProperty(raw_ctx, ptr::null_mut(), object.raw, atom) };
        if had_own < 0 {
            unsafe { qjs::JS_FreeAtom(raw_ctx, atom) };
            set_pending_exception(global, exception);
            return;
        }
        // JS_SetProperty consumes its value reference. Keep the C handle's
        // reference alive independently so its later use/free remains valid.
        let assigned = unsafe { qjs::JS_DupValue(raw_ctx, value.raw) };
        let result = unsafe { qjs::JS_SetProperty(raw_ctx, object.raw, atom, assigned) };
        if result < 0 {
            unsafe { qjs::JS_FreeAtom(raw_ctx, atom) };
            set_pending_exception(global, exception);
            return;
        }
        let has_own = if had_own == 0 {
            unsafe { qjs::JS_GetOwnProperty(raw_ctx, ptr::null_mut(), object.raw, atom) }
        } else {
            had_own
        };
        if has_own < 0 {
            unsafe { qjs::JS_FreeAtom(raw_ctx, atom) };
            set_pending_exception(global, exception);
            return;
        }
        if has_own == 0 {
            // An inherited or exotic setter consumed the assignment. It must
            // not be replaced with a new own property, especially not undefined.
            unsafe { qjs::JS_FreeAtom(raw_ctx, atom) };
            return;
        }
        if had_own == 0 {
            let mut flags = qjs::JS_PROP_HAS_WRITABLE as core::ffi::c_int
                | qjs::JS_PROP_HAS_ENUMERABLE as core::ffi::c_int
                | qjs::JS_PROP_HAS_CONFIGURABLE as core::ffi::c_int;
            if attributes & JS_PROPERTY_ATTRIBUTE_READ_ONLY == 0 {
                flags |= qjs::JS_PROP_WRITABLE as core::ffi::c_int;
            }
            if attributes & JS_PROPERTY_ATTRIBUTE_DONT_ENUM == 0 {
                flags |= qjs::JS_PROP_ENUMERABLE as core::ffi::c_int;
            }
            if attributes & JS_PROPERTY_ATTRIBUTE_DONT_DELETE == 0 {
                flags |= qjs::JS_PROP_CONFIGURABLE as core::ffi::c_int;
            }
            // No value is supplied: this preserves the value assigned above.
            let result = unsafe {
                qjs::JS_DefineProperty(
                    raw_ctx,
                    object.raw,
                    atom,
                    qjs::JS_UNDEFINED,
                    qjs::JS_UNDEFINED,
                    qjs::JS_UNDEFINED,
                    flags,
                )
            };
            if result < 0 {
                unsafe { qjs::JS_FreeAtom(raw_ctx, atom) };
                set_pending_exception(global, exception);
                return;
            }
        }
        // SAFETY: atom was created in this context and is no longer needed.
        unsafe { qjs::JS_FreeAtom(raw_context(global), atom) };
        if result < 0 {
            set_pending_exception(global, exception);
        }
    });
}

struct NativeCallback {
    callback: JSObjectCallAsFunctionCallback,
    // The JS function is owned by this context and cannot outlive it because
    // all values are released before the context itself is destroyed.
    context: JSContextRef,
}

impl<'js> IntoJsFunc<'js, ()> for NativeCallback {
    fn param_requirements() -> ParamRequirement {
        ParamRequirement::any()
    }

    fn call<'a>(&self, params: Params<'a, 'js>) -> rquickjs::Result<Value<'js>> {
        let Some(callback) = self.callback else {
            return Ok(Value::new_undefined(params.ctx().clone()));
        };
        let quick_ctx = params.ctx();
        let raw_ctx = quick_ctx.as_raw().as_ptr();
        let ctx = self.context;
        // JNI may retain callback arguments after the native call returns.
        // Duplicate them into the same context-owned table as all other values;
        // JSValueProtect/Unprotect are intentionally redundant in this model.
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return Err(Error::Exception);
        };
        let function = tracked_dup(global, params.function().as_raw());
        let this = tracked_dup(global, params.this().as_raw());
        let arguments: Vec<JSValueRef> = (0..params.len())
            .map(|index| {
                tracked_dup(
                    global,
                    params.arg(index).expect("valid callback argument").as_raw(),
                )
            })
            .collect();
        let mut exception = ptr::null_mut();
        let returned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
            callback(
                ctx,
                function,
                this,
                arguments.len(),
                arguments.as_ptr(),
                &mut exception,
            )
        }));
        // Keep borrowed handles alive until both the exception and return value
        // have been copied. It is valid for a native callback to return one of
        // its arguments (or throw it through the exception out-parameter).
        let result = (|| {
            if returned.is_err() {
                // SAFETY: static format and message are valid NUL-terminated strings.
                unsafe {
                    qjs::JS_ThrowTypeError(
                        raw_ctx,
                        c"%s".as_ptr(),
                        c"native callback panicked".as_ptr(),
                    );
                }
                return Err(Error::Exception);
            }
            if !exception.is_null() {
                // SAFETY: the callback supplied a live borrowed exception value.
                let raw = unsafe { qjs::JS_DupValue(raw_ctx, (*exception).raw) };
                // SAFETY: JS_Throw consumes the duplicated reference.
                unsafe { qjs::JS_Throw(raw_ctx, raw) };
                return Err(Error::Exception);
            }
            match returned.unwrap_or(ptr::null_mut()) {
                value if value.is_null() => Ok(Value::new_undefined(quick_ctx.clone())),
                value => {
                    // SAFETY: callback results are borrowed values in this context.
                    // Value takes ownership of the duplicate and frees it normally.
                    let raw = unsafe { qjs::JS_DupValue(raw_ctx, (*value).raw) };
                    Ok(unsafe { Value::from_raw(quick_ctx.clone(), raw) })
                }
            }
        })();
        result
    }
}

/// # Safety
/// `ctx` must be live; `name` is copied. The callback must remain valid for
/// every invocation and all values it uses must belong to the calling context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectMakeFunctionWithCallback(
    ctx: JSContextRef,
    name: JSStringRef,
    call_as_function: JSObjectCallAsFunctionCallback,
) -> JSObjectRef {
    ffi(|| {
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return ptr::null_mut();
        };
        let name = c_string(name).map_or("", NeoJSString::text).to_owned();
        global.context.with(|quick_ctx| {
            match Function::new(
                quick_ctx.clone(),
                NativeCallback {
                    callback: call_as_function,
                    context: ctx,
                },
            )
            .and_then(|function| function.with_name(name))
            {
                // Track a duplicate so Function can release its own reference.
                Ok(function) => tracked_dup(global, function.as_raw()),
                Err(_) => ptr::null_mut(),
            }
        })
    })
}
