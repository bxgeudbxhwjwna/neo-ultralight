//! JavaScriptCore class support backed by native QuickJS classes.
//!
#![allow(non_snake_case)] // Field names are part of the JavaScriptCore C ABI.
//! Class definitions are copied into reference-counted storage. Every object
//! retains its class in an opaque record, so releasing the host's `JSClassRef`
//! cannot invalidate callbacks still referenced by a QuickJS runtime.
use crate::ffi;
use crate::javascript::{
    JSContextRef, JSObjectCallAsFunctionCallback, JSObjectRef, JSPropertyAttributes, JSStringRef,
    JSType, JSValueRef, NeoJSGlobalContext, NeoJSString, context_ref, raw_context, tracked_value,
    value_ref,
};
use core::ffi::{c_char, c_int, c_uint, c_void};
use rquickjs::qjs;
use std::cell::{Cell, RefCell, UnsafeCell};
use std::collections::HashSet;
use std::ffi::CStr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::Arc;

pub type JSClassRef = *mut NeoJSClass;
pub type JSPropertyNameAccumulatorRef = *mut NeoJSPropertyNameAccumulator;

pub type JSClassAttributes = core::ffi::c_uint;
pub const JS_CLASS_ATTRIBUTE_NONE: JSClassAttributes = 0;
pub const JS_CLASS_ATTRIBUTE_NO_AUTOMATIC_PROTOTYPE: JSClassAttributes = 1 << 1;

pub type JSObjectInitializeCallback =
    Option<unsafe extern "C" fn(ctx: JSContextRef, object: JSObjectRef)>;
pub type JSObjectFinalizeCallback = Option<unsafe extern "C" fn(object: JSObjectRef)>;
pub type JSObjectHasPropertyCallback = Option<
    unsafe extern "C" fn(
        ctx: JSContextRef,
        object: JSObjectRef,
        property_name: JSStringRef,
    ) -> bool,
>;
pub type JSObjectGetPropertyCallback = Option<
    unsafe extern "C" fn(
        ctx: JSContextRef,
        object: JSObjectRef,
        property_name: JSStringRef,
        exception: *mut JSValueRef,
    ) -> JSValueRef,
>;
pub type JSObjectSetPropertyCallback = Option<
    unsafe extern "C" fn(
        ctx: JSContextRef,
        object: JSObjectRef,
        property_name: JSStringRef,
        value: JSValueRef,
        exception: *mut JSValueRef,
    ) -> bool,
>;
pub type JSObjectDeletePropertyCallback = Option<
    unsafe extern "C" fn(
        ctx: JSContextRef,
        object: JSObjectRef,
        property_name: JSStringRef,
        exception: *mut JSValueRef,
    ) -> bool,
>;
pub type JSObjectGetPropertyNamesCallback = Option<
    unsafe extern "C" fn(
        ctx: JSContextRef,
        object: JSObjectRef,
        property_names: JSPropertyNameAccumulatorRef,
    ),
>;
pub type JSObjectCallAsConstructorCallback = Option<
    unsafe extern "C" fn(
        ctx: JSContextRef,
        constructor: JSObjectRef,
        argument_count: usize,
        arguments: *const JSValueRef,
        exception: *mut JSValueRef,
    ) -> JSObjectRef,
>;
pub type JSObjectHasInstanceCallback = Option<
    unsafe extern "C" fn(
        ctx: JSContextRef,
        constructor: JSObjectRef,
        possible_instance: JSValueRef,
        exception: *mut JSValueRef,
    ) -> bool,
>;
pub type JSObjectConvertToTypeCallback = Option<
    unsafe extern "C" fn(
        ctx: JSContextRef,
        object: JSObjectRef,
        type_: JSType,
        exception: *mut JSValueRef,
    ) -> JSValueRef,
>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct JSStaticValue {
    pub name: *const c_char,
    pub getProperty: JSObjectGetPropertyCallback,
    pub setProperty: JSObjectSetPropertyCallback,
    pub attributes: JSPropertyAttributes,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct JSStaticFunction {
    pub name: *const c_char,
    pub callAsFunction: JSObjectCallAsFunctionCallback,
    pub attributes: JSPropertyAttributes,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct JSClassDefinition {
    pub version: c_int,
    pub attributes: JSClassAttributes,
    pub className: *const c_char,
    pub parentClass: JSClassRef,
    pub staticValues: *const JSStaticValue,
    pub staticFunctions: *const JSStaticFunction,
    pub initialize: JSObjectInitializeCallback,
    pub finalize: JSObjectFinalizeCallback,
    pub hasProperty: JSObjectHasPropertyCallback,
    pub getProperty: JSObjectGetPropertyCallback,
    pub setProperty: JSObjectSetPropertyCallback,
    pub deleteProperty: JSObjectDeletePropertyCallback,
    pub getPropertyNames: JSObjectGetPropertyNamesCallback,
    pub callAsFunction: JSObjectCallAsFunctionCallback,
    pub callAsConstructor: JSObjectCallAsConstructorCallback,
    pub hasInstance: JSObjectHasInstanceCallback,
    pub convertToType: JSObjectConvertToTypeCallback,
    /// Opaque application data, present in class definition version 1000.
    pub privateData: *mut c_void,
}

#[allow(non_upper_case_globals)]
pub const kJSClassDefinitionEmpty: JSClassDefinition = JSClassDefinition {
    version: 0,
    attributes: JS_CLASS_ATTRIBUTE_NONE,
    className: ptr::null(),
    parentClass: ptr::null_mut(),
    staticValues: ptr::null(),
    staticFunctions: ptr::null(),
    initialize: None,
    finalize: None,
    hasProperty: None,
    getProperty: None,
    setProperty: None,
    deleteProperty: None,
    getPropertyNames: None,
    callAsFunction: None,
    callAsConstructor: None,
    hasInstance: None,
    convertToType: None,
    privateData: ptr::null_mut(),
};

struct StaticValue {
    name: JSStringRef,
    getter: JSObjectGetPropertyCallback,
    setter: JSObjectSetPropertyCallback,
    attributes: JSPropertyAttributes,
}

impl Drop for StaticValue {
    fn drop(&mut self) {
        // SAFETY: JSClassCreate retained this copied name exactly once.
        unsafe { crate::javascript::JSStringRelease(self.name) };
    }
}

struct StaticFunction {
    name: JSStringRef,
    callback: JSObjectCallAsFunctionCallback,
    attributes: JSPropertyAttributes,
}

impl Drop for StaticFunction {
    fn drop(&mut self) {
        // SAFETY: JSClassCreate retained this copied name exactly once.
        unsafe { crate::javascript::JSStringRelease(self.name) };
    }
}

pub struct NeoJSClass {
    name: Vec<u8>,
    definition: JSClassDefinition,
    parent: Option<Arc<NeoJSClass>>,
    values: Vec<StaticValue>,
    functions: Vec<StaticFunction>,
    // QuickJS retains this pointer in JS_NewClass. UnsafeCell also permits a
    // narrowly scoped delete recursion guard without aliasing UB.
    exotic: Box<UnsafeCell<qjs::JSClassExoticMethods>>,
}

struct ClassObject {
    context: JSContextRef,
    runtime: *mut qjs::JSRuntime,
    class: Arc<NeoJSClass>,
    private_data: UnsafeCell<*mut c_void>,
    // This raw handle borrows a stable allocation in NeoJSGlobalContext.values.
    object_handle: JSObjectRef,
    finalized: Cell<bool>,
}

#[derive(Default)]
struct ContextClassData {
    class_ids: Vec<(Arc<NeoJSClass>, qjs::JSClassID)>,
    // QuickJS does not expose replacement of its built-in global object.
    // Retain the class here and install its static members on that global;
    // private data remains the JNI-compatible object-identity side table.
    global_class: Option<(Arc<NeoJSClass>, JSObjectRef)>,
    // Boxes have stable addresses even when this vector removes an entry.
    objects: Vec<(usize, Arc<ClassObject>)>,
    closing: bool,
}

thread_local! {
    static CLASS_CONTEXTS: RefCell<Vec<(usize, ContextClassData)>> = const {
        RefCell::new(Vec::new())
    };
}

pub struct NeoJSPropertyNameAccumulator {
    names: Vec<JSStringRef>,
}

impl Drop for NeoJSPropertyNameAccumulator {
    fn drop(&mut self) {
        for name in self.names.drain(..) {
            // SAFETY: each name is retained once for this accumulator.
            unsafe { crate::javascript::JSStringRelease(name) };
        }
    }
}

#[derive(Clone, Copy)]
enum StaticMemberKind {
    Getter(usize),
    Setter(usize),
    Function(usize),
}

struct StaticMemberClosure {
    context: JSContextRef,
    class: Arc<NeoJSClass>,
    // The callback receiver is supplied by QuickJS. Keeping a strong native
    // reference to the host here would make its own accessor an untraceable
    // reference cycle that QuickJS cannot collect.
    kind: StaticMemberKind,
}

unsafe extern "C" fn release_static_closure(opaque: *mut c_void) {
    if !opaque.is_null() {
        // SAFETY: QuickJS calls this once with the Box supplied below.
        drop(unsafe { Box::from_raw(opaque.cast::<StaticMemberClosure>()) });
    }
}

fn with_context_data<R>(
    ctx: *mut qjs::JSContext,
    f: impl FnOnce(&mut ContextClassData) -> R,
) -> Option<R> {
    CLASS_CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let (_, data) = contexts
            .iter_mut()
            .find(|(candidate, _)| *candidate == ctx as usize)?;
        Some(f(data))
    })
}

fn with_class_object<R>(
    ctx: *mut qjs::JSContext,
    object: qjs::JSValue,
    f: impl FnOnce(&ClassObject) -> R,
) -> Option<R> {
    // SAFETY: object is a live value supplied by QuickJS.
    let class_id = unsafe { qjs::JS_GetClassID(object) };
    let record = with_context_data(ctx, |data| {
        let (class, _) = data
            .class_ids
            .iter()
            .find(|(_, candidate)| *candidate == class_id)?;
        // SAFETY: class_id is registered and object is live.
        let opaque = unsafe { qjs::JS_GetOpaque(object, class_id) };
        if opaque.is_null() {
            return None;
        }
        // SAFETY: every opaque record for this class is an Arc<ClassObject>.
        let record = unsafe { &*opaque.cast::<ClassObject>() };
        Arc::ptr_eq(&record.class, class).then(|| {
            // Recover a strong reference without consuming the opaque one.
            unsafe { Arc::increment_strong_count(opaque.cast::<ClassObject>()) };
            unsafe { Arc::from_raw(opaque.cast::<ClassObject>()) }
        })
    })??;
    // Do not hold CLASS_CONTEXTS borrowed while arbitrary native code runs.
    Some(f(&record))
}

fn parent_chain(mut class: &Arc<NeoJSClass>, mut f: impl FnMut(&NeoJSClass)) {
    loop {
        f(class);
        let Some(parent) = &class.parent else {
            break;
        };
        class = parent;
    }
}

fn inherited<T: Copy>(
    class: &Arc<NeoJSClass>,
    select: impl Fn(&JSClassDefinition) -> Option<T>,
) -> Option<T> {
    let mut result = None;
    parent_chain(class, |class| {
        if result.is_none() {
            result = select(&class.definition);
        }
    });
    result
}

// The raw arguments are owned by QuickJS for the entire C callback. Stable
// handles are needed only when a value escapes the callback through the public
// value table; transient duplicates otherwise accumulate as permanent roots.
fn borrowed_handle(raw: qjs::JSValue, context: *mut qjs::JSContext) -> JSValueRef {
    Box::into_raw(Box::new(crate::javascript::NeoJSValue {
        raw,
        context,
        protect_count: 0,
    }))
}

struct BorrowedHandles(*mut qjs::JSContext, Vec<JSValueRef>);

impl BorrowedHandles {
    fn new(global: JSContextRef) -> Self {
        let context = unsafe { context_ref(global) }.map_or(ptr::null_mut(), raw_context);
        Self(context, Vec::new())
    }

    fn add(&mut self, raw: qjs::JSValue) -> JSValueRef {
        let handle = borrowed_handle(raw, self.0);
        self.1.push(handle);
        handle
    }
}

impl Drop for BorrowedHandles {
    fn drop(&mut self) {
        for handle in self.1.drain(..) {
            // A protected argument may become a long-lived Java collector
            // handle. Preserve it in the context's stable value table.
            let protected = unsafe { handle.as_ref() }.is_some_and(|value| value.protect_count > 0);
            let value = unsafe { Box::from_raw(handle) };
            if protected {
                if let Some(global) = unsafe { context_ref((*value).context.cast()) } {
                    global.values.borrow_mut().push(value);
                }
            }
        }
    }
}

fn duplicate_handle(ctx: JSContextRef, raw: qjs::JSValue) -> JSValueRef {
    // SAFETY: all callbacks and class objects retain their global context.
    let Some(global) = (unsafe { context_ref(ctx) }) else {
        return ptr::null_mut();
    };
    let raw = unsafe { qjs::JS_DupValue(raw_context(global), raw) };
    tracked_value(global, raw)
}

fn callback_arguments(
    global: JSContextRef,
    argc: c_int,
    argv: *mut qjs::JSValue,
) -> Vec<JSValueRef> {
    if argc <= 0 || argv.is_null() {
        return Vec::new();
    }
    // SAFETY: QuickJS supplies argc readable argument values.
    let values = unsafe { std::slice::from_raw_parts(argv, argc as usize) };
    values
        .iter()
        .map(|raw| duplicate_handle(global, *raw))
        .collect()
}

unsafe fn throw_callback_exception(
    ctx: *mut qjs::JSContext,
    exception: JSValueRef,
) -> qjs::JSValue {
    if exception.is_null() {
        return qjs::JS_EXCEPTION;
    }
    // SAFETY: callback exceptions are context-owned live values.
    let raw = unsafe { qjs::JS_DupValue(ctx, (*exception).raw) };
    // SAFETY: JS_Throw consumes the duplicate.
    unsafe { qjs::JS_Throw(ctx, raw) }
}

fn callback_panicked(ctx: *mut qjs::JSContext) {
    // SAFETY: both strings are static and NUL terminated.
    unsafe {
        qjs::JS_ThrowTypeError(ctx, c"%s".as_ptr(), c"JSClass callback panicked".as_ptr());
    }
}

fn callback_return(
    ctx: *mut qjs::JSContext,
    returned: JSValueRef,
    exception: JSValueRef,
) -> qjs::JSValue {
    if !exception.is_null() {
        return unsafe { throw_callback_exception(ctx, exception) };
    }
    if returned.is_null() {
        qjs::JS_UNDEFINED
    } else {
        // SAFETY: returned handles borrow a value owned by this context.
        unsafe { qjs::JS_DupValue(ctx, (*returned).raw) }
    }
}

unsafe extern "C" fn class_call(
    ctx: *mut qjs::JSContext,
    function: qjs::JSValue,
    this: qjs::JSValue,
    argc: c_int,
    argv: *mut qjs::JSValue,
    flags: c_int,
) -> qjs::JSValue {
    let result = catch_unwind(AssertUnwindSafe(|| {
        with_class_object(ctx, function, |record| {
            let global = record.context;
            let function_handle = duplicate_handle(global, function);
            let arguments = callback_arguments(global, argc, argv);
            let mut exception = ptr::null_mut();
            let returned = if flags & qjs::JS_CALL_FLAG_CONSTRUCTOR as c_int != 0 {
                let Some(callback) =
                    inherited(&record.class, |definition| definition.callAsConstructor)
                else {
                    return unsafe {
                        qjs::JS_ThrowTypeError(
                            ctx,
                            c"%s".as_ptr(),
                            c"object is not a constructor".as_ptr(),
                        )
                    };
                };
                unsafe {
                    callback(
                        global,
                        function_handle,
                        arguments.len(),
                        arguments.as_ptr(),
                        &mut exception,
                    )
                }
            } else {
                let Some(callback) =
                    inherited(&record.class, |definition| definition.callAsFunction)
                else {
                    return unsafe {
                        qjs::JS_ThrowTypeError(
                            ctx,
                            c"%s".as_ptr(),
                            c"object is not callable".as_ptr(),
                        )
                    };
                };
                let this_handle = duplicate_handle(global, this);
                unsafe {
                    callback(
                        global,
                        function_handle,
                        this_handle,
                        arguments.len(),
                        arguments.as_ptr(),
                        &mut exception,
                    )
                }
            };
            callback_return(ctx, returned, exception)
        })
        .unwrap_or(qjs::JS_UNDEFINED)
    }));
    result.unwrap_or_else(|_| {
        callback_panicked(ctx);
        qjs::JS_EXCEPTION
    })
}

fn finalize_record(record: &ClassObject) {
    if record.finalized.replace(true) {
        return;
    }
    finalize_class(&record.class, record.object_handle);
}

fn initialize_class(class: &Arc<NeoJSClass>, ctx: JSContextRef, handle: JSObjectRef) {
    if let Some(parent) = &class.parent {
        initialize_class(parent, ctx, handle);
    }
    if let Some(callback) = class.definition.initialize {
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe { callback(ctx, handle) }));
    }
}

fn finalize_class(class: &Arc<NeoJSClass>, handle: JSObjectRef) {
    parent_chain(class, |class| {
        if let Some(callback) = class.definition.finalize {
            let _ = catch_unwind(AssertUnwindSafe(|| unsafe { callback(handle) }));
        }
    });
}

unsafe extern "C" fn class_finalizer(runtime: *mut qjs::JSRuntime, object: qjs::JSValue) {
    let pointer = unsafe { qjs::JS_VALUE_GET_PTR(object) } as usize;
    if pointer == 0 {
        return;
    }
    let found = CLASS_CONTEXTS.with(|contexts| {
        let contexts = contexts.borrow();
        contexts.iter().find_map(|(_, data)| {
            data.objects
                .iter()
                .find(|(candidate, record)| *candidate == pointer && record.runtime == runtime)
                .map(|(_, record)| (record.clone(), data.closing))
        })
    });
    let Some((record, closing)) = found else {
        return;
    };
    if closing || record.finalized.get() {
        return;
    }
    // Keep the identity registered and the handle's QuickJS value intact while
    // user finalizers query or clear private data. No RefCell is borrowed here.
    finalize_record(&record);
    CLASS_CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        for (_, data) in contexts.iter_mut() {
            if let Some(index) = data.objects.iter().position(|(candidate, current)| {
                *candidate == pointer && current.runtime == runtime && Arc::ptr_eq(current, &record)
            }) {
                data.objects.swap_remove(index);
                break;
            }
        }
    });
}

fn empty_descriptor() -> qjs::JSPropertyDescriptor {
    qjs::JSPropertyDescriptor {
        flags: 0,
        value: qjs::JS_UNDEFINED,
        getter: qjs::JS_UNDEFINED,
        setter: qjs::JS_UNDEFINED,
    }
}

unsafe fn free_descriptor(ctx: *mut qjs::JSContext, descriptor: &qjs::JSPropertyDescriptor) {
    unsafe {
        qjs::JS_FreeValue(ctx, descriptor.value);
        qjs::JS_FreeValue(ctx, descriptor.getter);
        qjs::JS_FreeValue(ctx, descriptor.setter);
    }
}

fn make_name(ctx: *mut qjs::JSContext, atom: qjs::JSAtom) -> Option<JSStringRef> {
    // Preserve exact UTF-16 names, including lone surrogates and embedded NUL.
    let value = unsafe { qjs::JS_AtomToValue(ctx, atom) };
    if unsafe { qjs::JS_IsException(value) } {
        return None;
    }
    let mut length = 0;
    let buffer = unsafe { qjs::JS_ToCStringLenUTF16(ctx, &mut length, value) };
    unsafe { qjs::JS_FreeValue(ctx, value) };
    if buffer.is_null() {
        return None;
    }
    let chars = unsafe {
        std::slice::from_raw_parts(
            buffer,
            length.try_into().expect("property name is too long"),
        )
    };
    let name = Arc::into_raw(Arc::new(NeoJSString::from_utf16(chars))).cast_mut();
    unsafe { qjs::JS_FreeCStringUTF16(ctx, buffer) };
    Some(name)
}

fn make_atom(ctx: *mut qjs::JSContext, name: JSStringRef) -> Option<qjs::JSAtom> {
    // SAFETY: names are constructed and owned by this module.
    let name = unsafe { name.as_ref()? };
    let string = unsafe {
        qjs::JS_NewStringUTF16(
            ctx,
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
    // SAFETY: string is owned in this context.
    let atom = unsafe { qjs::JS_ValueToAtom(ctx, string) };
    unsafe { qjs::JS_FreeValue(ctx, string) };
    (atom != qjs::JS_ATOM_NULL).then_some(atom)
}

fn get_from_prototype(
    ctx: *mut qjs::JSContext,
    object: qjs::JSValue,
    atom: qjs::JSAtom,
    receiver: qjs::JSValue,
) -> qjs::JSValue {
    let prototype = unsafe { qjs::JS_GetPrototype(ctx, object) };
    if unsafe { qjs::JS_IsException(prototype) } {
        return qjs::JS_EXCEPTION;
    }
    if unsafe { qjs::JS_IsNull(prototype) || qjs::JS_IsUndefined(prototype) } {
        unsafe { qjs::JS_FreeValue(ctx, prototype) };
        return qjs::JS_UNDEFINED;
    }
    // JS_GetProperty always uses the prototype as the receiver. Walk the
    // public descriptor chain instead so inherited accessors see the original
    // receiver, matching [[Get]] without requiring private QuickJS symbols.
    let mut current = prototype;
    let mut depth = 0usize;
    let result = loop {
        if depth >= 1024 {
            unsafe {
                qjs::JS_ThrowTypeError(
                    ctx,
                    c"%s".as_ptr(),
                    c"prototype chain is too deep".as_ptr(),
                );
            }
            unsafe { qjs::JS_FreeValue(ctx, current) };
            break qjs::JS_EXCEPTION;
        }
        let mut descriptor = empty_descriptor();
        let found = unsafe { qjs::JS_GetOwnProperty(ctx, &mut descriptor, current, atom) };
        if found < 0 {
            unsafe { free_descriptor(ctx, &descriptor) };
            unsafe { qjs::JS_FreeValue(ctx, current) };
            break qjs::JS_EXCEPTION;
        }
        if found > 0 {
            let value = if descriptor.flags & qjs::JS_PROP_GETSET as c_int != 0 {
                if unsafe { qjs::JS_IsFunction(ctx, descriptor.getter) } {
                    unsafe { qjs::JS_Call(ctx, descriptor.getter, receiver, 0, ptr::null_mut()) }
                } else {
                    qjs::JS_UNDEFINED
                }
            } else {
                unsafe { qjs::JS_DupValue(ctx, descriptor.value) }
            };
            unsafe { free_descriptor(ctx, &descriptor) };
            unsafe { qjs::JS_FreeValue(ctx, current) };
            break value;
        }
        unsafe { free_descriptor(ctx, &descriptor) };
        let next = unsafe { qjs::JS_GetPrototype(ctx, current) };
        unsafe { qjs::JS_FreeValue(ctx, current) };
        if unsafe { qjs::JS_IsException(next) } {
            break qjs::JS_EXCEPTION;
        }
        if unsafe { qjs::JS_IsNull(next) || qjs::JS_IsUndefined(next) } {
            unsafe { qjs::JS_FreeValue(ctx, next) };
            break qjs::JS_UNDEFINED;
        }
        current = next;
        depth += 1;
    };
    result
}

unsafe extern "C" fn get_own_property(
    ctx: *mut qjs::JSContext,
    descriptor: *mut qjs::JSPropertyDescriptor,
    object: qjs::JSValue,
    atom: qjs::JSAtom,
) -> c_int {
    // Real own properties are handled before this exotic hook by QuickJS.
    // A descriptor is needed for virtual names returned by get_own_property_names.
    if descriptor.is_null() {
        return 0;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        unsafe { *descriptor = empty_descriptor() };
        with_class_object(ctx, object, |record| {
            let Some(name) = make_name(ctx, atom) else {
                return -1;
            };
            if inherited(&record.class, |definition| definition.getProperty).is_none()
                && inherited(&record.class, |definition| definition.hasProperty).is_none()
                && inherited(&record.class, |definition| definition.getPropertyNames).is_none()
            {
                unsafe { crate::javascript::JSStringRelease(name) };
                return 0;
            }
            // Enumeration must not execute a dynamic getter. QuickJS's exotic
            // API has no lazy descriptor; expose an enumerable virtual name and
            // defer its value to the ordinary get_property hook.
            unsafe { crate::javascript::JSStringRelease(name) };
            unsafe {
                (*descriptor).flags = qjs::JS_PROP_WRITABLE as c_int
                    | qjs::JS_PROP_ENUMERABLE as c_int
                    | qjs::JS_PROP_CONFIGURABLE as c_int;
            }
            1
        })
        .unwrap_or(0)
    }));
    result.unwrap_or_else(|_| {
        callback_panicked(ctx);
        -1
    })
}

unsafe extern "C" fn get_property(
    ctx: *mut qjs::JSContext,
    object: qjs::JSValue,
    atom: qjs::JSAtom,
    receiver: qjs::JSValue,
) -> qjs::JSValue {
    // QuickJS already checked real own properties, including static members.
    let result = catch_unwind(AssertUnwindSafe(|| {
        with_class_object(ctx, object, |record| {
            let global = record.context;
            let Some(name) = make_name(ctx, atom) else {
                return qjs::JS_EXCEPTION;
            };
            let object_handle = duplicate_handle(global, object);
            let mut result = None;
            parent_chain(&record.class, |class| {
                if result.is_some() {
                    return;
                }
                if let Some(callback) = class.definition.getProperty {
                    let mut exception = ptr::null_mut();
                    let returned = unsafe { callback(global, object_handle, name, &mut exception) };
                    if !exception.is_null() {
                        result = Some(unsafe { throw_callback_exception(ctx, exception) });
                    } else if !returned.is_null() {
                        // SAFETY: callback results borrow values from this context.
                        result = Some(unsafe { qjs::JS_DupValue(ctx, (*returned).raw) });
                    }
                }
            });
            unsafe { crate::javascript::JSStringRelease(name) };
            result.unwrap_or_else(|| get_from_prototype(ctx, object, atom, receiver))
        })
        .unwrap_or_else(|| get_from_prototype(ctx, object, atom, receiver))
    }));
    result.unwrap_or_else(|_| {
        callback_panicked(ctx);
        qjs::JS_EXCEPTION
    })
}

unsafe extern "C" fn set_property(
    ctx: *mut qjs::JSContext,
    object: qjs::JSValue,
    atom: qjs::JSAtom,
    value: qjs::JSValue,
    receiver: qjs::JSValue,
    flags: c_int,
) -> c_int {
    // Real own properties and setters are consumed before this hook.
    let result = catch_unwind(AssertUnwindSafe(|| {
        with_class_object(ctx, object, |record| {
            let global = record.context;
            let Some(name) = make_name(ctx, atom) else {
                return -1;
            };
            let object_handle = duplicate_handle(global, object);
            let value_handle = duplicate_handle(global, value);
            let mut outcome = None;
            parent_chain(&record.class, |class| {
                if outcome.is_some() {
                    return;
                }
                if let Some(callback) = class.definition.setProperty {
                    let mut exception = ptr::null_mut();
                    let handled = unsafe {
                        callback(global, object_handle, name, value_handle, &mut exception)
                    };
                    if !exception.is_null() {
                        unsafe { throw_callback_exception(ctx, exception) };
                        outcome = Some(-1);
                    } else if handled {
                        outcome = Some(1);
                    }
                }
            });
            unsafe { crate::javascript::JSStringRelease(name) };
            match outcome {
                Some(result) if result < 0 => return -1,
                Some(_) => return 1,
                None => {}
            }

            let result = unsafe {
                qjs::JS_DefineProperty(
                    ctx,
                    receiver,
                    atom,
                    value,
                    qjs::JS_UNDEFINED,
                    qjs::JS_UNDEFINED,
                    qjs::JS_PROP_HAS_VALUE as c_int
                        | qjs::JS_PROP_HAS_WRITABLE as c_int
                        | qjs::JS_PROP_WRITABLE as c_int
                        | qjs::JS_PROP_HAS_ENUMERABLE as c_int
                        | qjs::JS_PROP_ENUMERABLE as c_int
                        | qjs::JS_PROP_HAS_CONFIGURABLE as c_int
                        | qjs::JS_PROP_CONFIGURABLE as c_int
                        | (flags & (qjs::JS_PROP_THROW | qjs::JS_PROP_THROW_STRICT) as c_int),
                )
            };
            if result < 0 { -1 } else { 1 }
        })
        .unwrap_or(-1)
    }));
    result.unwrap_or_else(|_| {
        callback_panicked(ctx);
        -1
    })
}

fn has_in_prototype(ctx: *mut qjs::JSContext, object: qjs::JSValue, atom: qjs::JSAtom) -> c_int {
    let prototype = unsafe { qjs::JS_GetPrototype(ctx, object) };
    if unsafe { qjs::JS_IsException(prototype) } {
        return -1;
    }
    if unsafe { qjs::JS_IsNull(prototype) || qjs::JS_IsUndefined(prototype) } {
        unsafe { qjs::JS_FreeValue(ctx, prototype) };
        return 0;
    }
    let result = unsafe { qjs::JS_HasProperty(ctx, prototype, atom) };
    unsafe { qjs::JS_FreeValue(ctx, prototype) };
    result
}

unsafe extern "C" fn has_property(
    ctx: *mut qjs::JSContext,
    object: qjs::JSValue,
    atom: qjs::JSAtom,
) -> c_int {
    // QuickJS checks real own properties before invoking this hook.
    let result = catch_unwind(AssertUnwindSafe(|| {
        with_class_object(ctx, object, |record| {
            let global = record.context;
            let Some(name) = make_name(ctx, atom) else {
                return -1;
            };
            let object_handle = duplicate_handle(global, object);
            let mut outcome = None;
            parent_chain(&record.class, |class| {
                if outcome.is_some() {
                    return;
                }
                if let Some(callback) = class.definition.hasProperty {
                    if unsafe { callback(global, object_handle, name) } {
                        outcome = Some(1);
                    }
                } else if let Some(callback) = class.definition.getProperty {
                    let mut exception = ptr::null_mut();
                    let returned = unsafe { callback(global, object_handle, name, &mut exception) };
                    if !exception.is_null() {
                        unsafe { throw_callback_exception(ctx, exception) };
                        outcome = Some(-1);
                    } else if !returned.is_null() {
                        outcome = Some(1);
                    }
                }
            });
            unsafe { crate::javascript::JSStringRelease(name) };
            if let Some(result) = outcome {
                return result;
            }

            has_in_prototype(ctx, object, atom)
        })
        .unwrap_or_else(|| has_in_prototype(ctx, object, atom))
    }));
    result.unwrap_or_else(|_| {
        callback_panicked(ctx);
        -1
    })
}

unsafe extern "C" fn delete_property(
    ctx: *mut qjs::JSContext,
    object: qjs::JSValue,
    atom: qjs::JSAtom,
) -> c_int {
    let result = catch_unwind(AssertUnwindSafe(|| {
        with_class_object(ctx, object, |record| {
            // QuickJS already handles real own properties and their flags.
            let global = record.context;
            let Some(name) = make_name(ctx, atom) else {
                return -1;
            };
            let object_handle = duplicate_handle(global, object);
            let mut outcome = None;
            parent_chain(&record.class, |class| {
                if outcome.is_some() {
                    return;
                }
                if let Some(callback) = class.definition.deleteProperty {
                    let mut exception = ptr::null_mut();
                    let deleted = unsafe { callback(global, object_handle, name, &mut exception) };
                    if !exception.is_null() {
                        unsafe { throw_callback_exception(ctx, exception) };
                        outcome = Some(-1);
                    } else if deleted {
                        outcome = Some(1);
                    }
                }
            });
            unsafe { crate::javascript::JSStringRelease(name) };
            match outcome {
                Some(result) if result < 0 => -1,
                Some(_) | None => 1,
            }
        })
        .unwrap_or(1)
    }));
    result.unwrap_or_else(|_| {
        callback_panicked(ctx);
        -1
    })
}

unsafe extern "C" fn get_own_property_names(
    ctx: *mut qjs::JSContext,
    output: *mut *mut qjs::JSPropertyEnum,
    length: *mut u32,
    object: qjs::JSValue,
) -> c_int {
    if output.is_null() || length.is_null() {
        return -1;
    }
    unsafe {
        *output = ptr::null_mut();
        *length = 0;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        with_class_object(ctx, object, |record| {
            let global = record.context;
            let object_handle = duplicate_handle(global, object);
            let mut accumulator = Box::new(NeoJSPropertyNameAccumulator { names: Vec::new() });
            parent_chain(&record.class, |class| {
                if let Some(callback) = class.definition.getPropertyNames {
                    unsafe { callback(global, object_handle, &mut *accumulator) };
                }
            });
            let mut seen = HashSet::new();
            let mut atoms = Vec::new();
            let free_atoms = |atoms: &mut Vec<qjs::JSAtom>| {
                for atom in atoms.drain(..) {
                    unsafe { qjs::JS_FreeAtom(ctx, atom) };
                }
            };
            for name in &accumulator.names {
                let Some(atom) = make_atom(ctx, *name) else {
                    free_atoms(&mut atoms);
                    return -1;
                };
                if seen.insert(atom) {
                    atoms.push(atom);
                } else {
                    unsafe { qjs::JS_FreeAtom(ctx, atom) };
                }
            }
            let Some(byte_length) = atoms
                .len()
                .checked_mul(std::mem::size_of::<qjs::JSPropertyEnum>())
            else {
                free_atoms(&mut atoms);
                return -1;
            };
            if atoms.is_empty() {
                return 0;
            }
            if atoms.len() > u32::MAX as usize {
                free_atoms(&mut atoms);
                return -1;
            }
            // QuickJS takes ownership of this allocation and its atoms.
            let memory = unsafe {
                qjs::js_malloc(
                    ctx,
                    byte_length.try_into().expect("property list is too long"),
                )
            }
            .cast::<qjs::JSPropertyEnum>();
            if memory.is_null() {
                free_atoms(&mut atoms);
                return -1;
            }
            for (index, atom) in atoms.iter().enumerate() {
                unsafe {
                    memory.add(index).write(qjs::JSPropertyEnum {
                        is_enumerable: true,
                        atom: *atom,
                    });
                }
            }
            unsafe {
                *output = memory;
                *length = atoms.len() as u32;
            }
            0
        })
        .unwrap_or(0)
    }));
    result.unwrap_or_else(|_| {
        callback_panicked(ctx);
        -1
    })
}

unsafe extern "C" fn static_member_call(
    ctx: *mut qjs::JSContext,
    this: qjs::JSValue,
    argc: c_int,
    argv: *mut qjs::JSValue,
    _magic: c_int,
    opaque: *mut c_void,
) -> qjs::JSValue {
    if opaque.is_null() {
        return qjs::JS_UNDEFINED;
    }
    // SAFETY: opaque is retained by QuickJS for the function's lifetime.
    let closure = unsafe { &*opaque.cast::<StaticMemberClosure>() };
    let global = closure.context;
    let result = catch_unwind(AssertUnwindSafe(|| match closure.kind {
        StaticMemberKind::Function(index) => {
            let Some(callback) = closure.class.functions[index].callback else {
                return qjs::JS_UNDEFINED;
            };
            // JSC uses function.name to dispatch static callbacks. A plain
            // function with the exact member name provides that contract
            // without exposing the host object as if it were a function.
            let name = unsafe { &*closure.class.functions[index].name };
            let mut name_bytes = name.text().as_bytes().to_vec();
            name_bytes.push(0);
            let function_value = unsafe {
                qjs::JS_NewCFunction2(
                    ctx,
                    None,
                    name_bytes.as_ptr().cast(),
                    0,
                    qjs::JSCFunctionEnum_JS_CFUNC_generic as c_uint,
                    0,
                )
            };
            let function = if unsafe { qjs::JS_IsException(function_value) } {
                return qjs::JS_EXCEPTION;
            } else {
                tracked_value(unsafe { context_ref(global).unwrap() }, function_value)
            };
            let this = duplicate_handle(global, this);
            let arguments = callback_arguments(global, argc, argv);
            let mut exception = ptr::null_mut();
            let returned = unsafe {
                callback(
                    global,
                    function,
                    this,
                    arguments.len(),
                    arguments.as_ptr(),
                    &mut exception,
                )
            };
            callback_return(ctx, returned, exception)
        }
        StaticMemberKind::Getter(index) => {
            let value = &closure.class.values[index];
            let Some(callback) = value.getter else {
                return qjs::JS_UNDEFINED;
            };
            let object = duplicate_handle(global, this);
            let name = unsafe { crate::javascript::JSStringRetain(value.name) };
            let mut exception = ptr::null_mut();
            let returned = unsafe { callback(global, object, name, &mut exception) };
            unsafe { crate::javascript::JSStringRelease(name) };
            callback_return(ctx, returned, exception)
        }
        StaticMemberKind::Setter(index) => {
            let value = &closure.class.values[index];
            let Some(callback) = value.setter else {
                return qjs::JS_UNDEFINED;
            };
            let object = duplicate_handle(global, this);
            let name = unsafe { crate::javascript::JSStringRetain(value.name) };
            let argument = if argc > 0 && !argv.is_null() {
                duplicate_handle(global, unsafe { *argv })
            } else {
                duplicate_handle(global, qjs::JS_UNDEFINED)
            };
            let mut exception = ptr::null_mut();
            unsafe { callback(global, object, name, argument, &mut exception) };
            unsafe { crate::javascript::JSStringRelease(name) };
            if exception.is_null() {
                qjs::JS_UNDEFINED
            } else {
                unsafe { throw_callback_exception(ctx, exception) }
            }
        }
    }));
    result.unwrap_or_else(|_| {
        callback_panicked(ctx);
        qjs::JS_EXCEPTION
    })
}

fn member_flags(attributes: JSPropertyAttributes) -> c_int {
    let attributes = attributes as c_uint;
    let mut flags = 0;
    if attributes & crate::javascript::JS_PROPERTY_ATTRIBUTE_DONT_ENUM == 0 {
        flags |= qjs::JS_PROP_ENUMERABLE as c_int;
    }
    if attributes & crate::javascript::JS_PROPERTY_ATTRIBUTE_DONT_DELETE == 0 {
        flags |= qjs::JS_PROP_CONFIGURABLE as c_int;
    }
    if attributes & crate::javascript::JS_PROPERTY_ATTRIBUTE_READ_ONLY == 0 {
        flags |= qjs::JS_PROP_WRITABLE as c_int;
    }
    flags
}

fn new_static_closure(
    ctx: JSContextRef,
    raw_ctx: *mut qjs::JSContext,
    _object: qjs::JSValue,
    class: &Arc<NeoJSClass>,
    name: JSStringRef,
    kind: StaticMemberKind,
    length: c_int,
) -> qjs::JSValue {
    let closure = Box::new(StaticMemberClosure {
        context: ctx,
        class: class.clone(),
        kind,
    });
    let name = unsafe { &*name };
    let mut name_bytes = name.text().as_bytes().to_vec();
    name_bytes.push(0);
    unsafe {
        qjs::JS_NewCClosure(
            raw_ctx,
            Some(static_member_call),
            name_bytes.as_ptr().cast(),
            Some(release_static_closure),
            length,
            0,
            Box::into_raw(closure).cast(),
        )
    }
}

fn install_statics(
    ctx: JSContextRef,
    raw_ctx: *mut qjs::JSContext,
    object: qjs::JSValue,
    class: &Arc<NeoJSClass>,
) -> bool {
    if let Some(parent) = &class.parent {
        if !install_statics(ctx, raw_ctx, object, parent) {
            return false;
        }
    }
    for (index, value) in class.values.iter().enumerate() {
        let Some(atom) = make_atom(raw_ctx, value.name) else {
            return false;
        };
        let getter = if value.getter.is_some() {
            new_static_closure(
                ctx,
                raw_ctx,
                object,
                class,
                value.name,
                StaticMemberKind::Getter(index),
                0,
            )
        } else {
            qjs::JS_UNDEFINED
        };
        let setter = if value.setter.is_some()
            && value.attributes & crate::javascript::JS_PROPERTY_ATTRIBUTE_READ_ONLY == 0
        {
            new_static_closure(
                ctx,
                raw_ctx,
                object,
                class,
                value.name,
                StaticMemberKind::Setter(index),
                1,
            )
        } else {
            qjs::JS_UNDEFINED
        };
        if unsafe { qjs::JS_IsException(getter) || qjs::JS_IsException(setter) } {
            unsafe {
                qjs::JS_FreeValue(raw_ctx, getter);
                qjs::JS_FreeValue(raw_ctx, setter);
                qjs::JS_FreeAtom(raw_ctx, atom);
            }
            return false;
        }
        let result = unsafe {
            qjs::JS_DefinePropertyGetSet(
                raw_ctx,
                object,
                atom,
                getter,
                setter,
                member_flags(value.attributes),
            )
        };
        unsafe { qjs::JS_FreeAtom(raw_ctx, atom) };
        if result < 0 {
            return false;
        }
    }
    for (index, function) in class.functions.iter().enumerate() {
        let Some(atom) = make_atom(raw_ctx, function.name) else {
            return false;
        };
        let closure = new_static_closure(
            ctx,
            raw_ctx,
            object,
            class,
            function.name,
            StaticMemberKind::Function(index),
            0,
        );
        let result = if unsafe { qjs::JS_IsException(closure) } {
            -1
        } else {
            unsafe {
                qjs::JS_DefinePropertyValue(
                    raw_ctx,
                    object,
                    atom,
                    closure,
                    member_flags(function.attributes),
                )
            }
        };
        unsafe { qjs::JS_FreeAtom(raw_ctx, atom) };
        if result < 0 {
            return false;
        }
    }
    true
}

fn register_class(global: JSContextRef, class: &Arc<NeoJSClass>) -> Option<qjs::JSClassID> {
    // SAFETY: the global context is live for this entire operation.
    let global_ref = unsafe { context_ref(global)? };
    let raw_ctx = raw_context(global_ref);
    let raw_runtime = unsafe { qjs::JS_GetRuntime(raw_ctx) };
    CLASS_CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let mut index = contexts
            .iter()
            .position(|(candidate, _)| *candidate == raw_ctx as usize);
        if index.is_none() {
            contexts.push((raw_ctx as usize, ContextClassData::default()));
            index = Some(contexts.len() - 1);
        }
        let data = &mut contexts[index?].1;
        if data.closing {
            return None;
        }
        if let Some((_, id)) = data
            .class_ids
            .iter()
            .find(|(candidate, _)| Arc::ptr_eq(candidate, class))
        {
            return Some(*id);
        }
        let mut id = 0;
        unsafe { qjs::JS_NewClassID(raw_runtime, &mut id) };
        let definition = qjs::JSClassDef {
            class_name: class.name.as_ptr().cast(),
            finalizer: Some(class_finalizer),
            gc_mark: None,
            call: (inherited(class, |definition| definition.callAsFunction).is_some()
                || inherited(class, |definition| definition.callAsConstructor).is_some())
            .then_some(class_call),
            exotic: class.exotic.get(),
        };
        if unsafe { qjs::JS_NewClass(raw_runtime, id, &definition) } < 0 {
            return None;
        }
        data.class_ids.push((class.clone(), id));
        Some(id)
    })
}

fn set_default_prototype(raw_ctx: *mut qjs::JSContext, object: qjs::JSValue, callable: bool) {
    let prototype = if callable {
        unsafe { qjs::JS_GetFunctionProto(raw_ctx) }
    } else {
        let ordinary = unsafe { qjs::JS_NewObject(raw_ctx) };
        if unsafe { qjs::JS_IsException(ordinary) } {
            return;
        }
        let prototype = unsafe { qjs::JS_GetPrototype(raw_ctx, ordinary) };
        unsafe { qjs::JS_FreeValue(raw_ctx, ordinary) };
        prototype
    };
    if !unsafe { qjs::JS_IsException(prototype) } {
        unsafe { qjs::JS_SetPrototype(raw_ctx, object, prototype) };
    }
    unsafe { qjs::JS_FreeValue(raw_ctx, prototype) };
}

fn create_class_object(
    ctx: JSContextRef,
    class: Arc<NeoJSClass>,
    data: *mut c_void,
) -> JSObjectRef {
    let Some(class_id) = register_class(ctx, &class) else {
        return ptr::null_mut();
    };
    let Some(global) = (unsafe { context_ref(ctx) }) else {
        return ptr::null_mut();
    };
    let raw_ctx = raw_context(global);
    let object = unsafe { qjs::JS_NewObjectClass(raw_ctx, class_id) };
    if unsafe { qjs::JS_IsException(object) } {
        return ptr::null_mut();
    }
    let callable = inherited(&class, |definition| definition.callAsFunction).is_some()
        || inherited(&class, |definition| definition.callAsConstructor).is_some();
    set_default_prototype(raw_ctx, object, callable);
    let handle = tracked_value(global, object);
    let pointer = unsafe { qjs::JS_VALUE_GET_PTR(object) } as usize;
    let record = Arc::new(ClassObject {
        context: ctx,
        runtime: unsafe { qjs::JS_GetRuntime(raw_ctx) },
        class: class.clone(),
        private_data: UnsafeCell::new(data),
        object_handle: handle,
        finalized: Cell::new(false),
    });
    let opaque = Arc::as_ptr(&record).cast_mut();
    let abort = |record: &Arc<ClassObject>| {
        CLASS_CONTEXTS.with(|contexts| {
            let mut contexts = contexts.borrow_mut();
            for (_, data) in contexts.iter_mut() {
                if let Some(index) = data.objects.iter().position(|(candidate, current)| {
                    *candidate == pointer && Arc::ptr_eq(current, record)
                }) {
                    data.objects.swap_remove(index);
                    break;
                }
            }
        });
        // Clear the opaque before releasing the QuickJS object: a failed
        // construction must not invoke the user's finalizer.
        unsafe { qjs::JS_SetOpaque(object, ptr::null_mut()) };
        let index = global
            .values
            .borrow()
            .iter()
            .position(|value| std::ptr::eq(value.as_ref(), unsafe { &*handle }));
        let removed = index.map(|index| global.values.borrow_mut().swap_remove(index));
        debug_assert!(removed.is_some());
        if let Some(value) = removed {
            // Drop the tracked reference after removing its public handle.
            unsafe { qjs::JS_FreeValue(raw_ctx, value.raw) };
        }
    };
    if unsafe { qjs::JS_SetOpaque(object, opaque.cast()) } < 0 {
        abort(&record);
        return ptr::null_mut();
    }
    let registered = CLASS_CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let Some((_, data)) = contexts
            .iter_mut()
            .find(|(candidate, _)| *candidate == raw_ctx as usize)
        else {
            return false;
        };
        data.objects.push((pointer, record.clone()));
        true
    });
    if !registered {
        abort(&record);
        return ptr::null_mut();
    }
    if inherited(&class, |definition| definition.callAsConstructor).is_some() {
        unsafe { qjs::JS_SetConstructorBit(raw_ctx, object, true) };
    }
    if !install_statics(ctx, raw_ctx, object, &class) {
        abort(&record);
        return ptr::null_mut();
    }
    initialize_class(&class, ctx, handle);
    handle
}

fn c_string_copy(pointer: *const c_char, fallback: &str) -> Vec<u8> {
    let mut bytes = if pointer.is_null() {
        fallback.as_bytes().to_vec()
    } else {
        // SAFETY: JSC requires class and member names to be NUL terminated.
        unsafe { CStr::from_ptr(pointer) }.to_bytes().to_vec()
    };
    bytes.push(0);
    bytes
}

fn copied_name(pointer: *const c_char) -> Option<JSStringRef> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: guaranteed by the JSStaticValue/JSStaticFunction contract.
    let string = unsafe { crate::javascript::JSStringCreateWithUTF8CString(pointer) };
    (!string.is_null()).then_some(string)
}

/// # Safety
/// `definition` and all non-null arrays and names must be readable. Every
/// string and array is copied before this function returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSClassCreate(definition: *const JSClassDefinition) -> JSClassRef {
    ffi(|| {
        let Some(definition) = (unsafe { definition.as_ref() }) else {
            return ptr::null_mut();
        };
        let parent = unsafe { definition.parentClass.as_ref() }.map(|parent| {
            let _ = parent;
            unsafe { Arc::increment_strong_count(definition.parentClass) };
            unsafe { Arc::from_raw(definition.parentClass) }
        });
        let mut values = Vec::new();
        if !definition.staticValues.is_null() {
            for index in 0.. {
                let value = unsafe { *definition.staticValues.add(index) };
                if value.name.is_null() {
                    break;
                }
                let Some(name) = copied_name(value.name) else {
                    return ptr::null_mut();
                };
                values.push(StaticValue {
                    name,
                    getter: value.getProperty,
                    setter: value.setProperty,
                    attributes: value.attributes,
                });
            }
        }
        let mut functions = Vec::new();
        if !definition.staticFunctions.is_null() {
            for index in 0.. {
                let function = unsafe { *definition.staticFunctions.add(index) };
                if function.name.is_null() {
                    break;
                }
                let Some(name) = copied_name(function.name) else {
                    return ptr::null_mut();
                };
                functions.push(StaticFunction {
                    name,
                    callback: function.callAsFunction,
                    attributes: function.attributes,
                });
            }
        }
        let class = NeoJSClass {
            name: c_string_copy(definition.className, "Object"),
            definition: JSClassDefinition {
                staticValues: ptr::null(),
                staticFunctions: ptr::null(),
                parentClass: ptr::null_mut(),
                ..*definition
            },
            parent,
            values,
            functions,
            exotic: Box::new(UnsafeCell::new(qjs::JSClassExoticMethods {
                get_own_property: Some(get_own_property),
                get_own_property_names: Some(get_own_property_names),
                delete_property: Some(delete_property),
                define_own_property: None,
                has_property: Some(has_property),
                get_property: Some(get_property),
                set_property: Some(set_property),
            })),
        };
        Arc::into_raw(Arc::new(class)).cast_mut()
    })
}

/// # Safety
/// `js_class` must be null or a live retained class reference.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSClassRetain(js_class: JSClassRef) -> JSClassRef {
    if !js_class.is_null() {
        unsafe { Arc::increment_strong_count(js_class) };
    }
    js_class
}

/// # Safety
/// `js_class` must be null or a live retained class reference and is consumed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSClassRelease(js_class: JSClassRef) {
    if !js_class.is_null() {
        unsafe { Arc::decrement_strong_count(js_class) };
    }
}

/// # Safety
/// Both handles must be live. `name` is retained by the accumulator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSPropertyNameAccumulatorAddName(
    accumulator: JSPropertyNameAccumulatorRef,
    name: JSStringRef,
) {
    let Some(accumulator) = (unsafe { accumulator.as_mut() }) else {
        return;
    };
    if name.is_null() {
        return;
    }
    unsafe { crate::javascript::JSStringRetain(name) };
    accumulator.names.push(name);
}

/// # Safety
/// `ctx` must be live. If supplied, `js_class` augments the constructor object;
/// `call_as_constructor` is invoked by both `new` and JSObjectCallAsConstructor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn JSObjectMakeConstructor(
    ctx: JSContextRef,
    js_class: JSClassRef,
    call_as_constructor: JSObjectCallAsConstructorCallback,
) -> JSObjectRef {
    ffi(|| {
        let class = if js_class.is_null() {
            let definition = JSClassDefinition {
                callAsConstructor: call_as_constructor,
                ..kJSClassDefinitionEmpty
            };
            // SAFETY: the temporary definition is deep-copied by JSClassCreate.
            unsafe { JSClassCreate(&definition) }
        } else {
            // A caller's class is immutable. Add the constructor callback in a
            // derived definition while retaining the original parent class.
            let original = unsafe { &*js_class };
            let definition = JSClassDefinition {
                className: original.name.as_ptr().cast(),
                parentClass: js_class,
                callAsConstructor: call_as_constructor,
                ..kJSClassDefinitionEmpty
            };
            // SAFETY: the name is copied and the parent is retained. Inherited
            // callbacks run exactly once through parentClass.
            unsafe { JSClassCreate(&definition) }
        };
        if class.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: create_class_object retains the new class in its object record.
        unsafe { Arc::increment_strong_count(class) };
        let class_ref = unsafe { Arc::from_raw(class) };
        let object = create_class_object(ctx, class_ref, ptr::null_mut());
        unsafe { JSClassRelease(class) };
        object
    })
}

/// # Safety
/// All handles must be live and belong to compatible contexts. The returned
/// object is rooted in `ctx` until that context is released.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn NeoJSObjectMakeWithClass(
    ctx: JSContextRef,
    js_class: JSClassRef,
    data: *mut c_void,
) -> JSObjectRef {
    ffi(|| {
        let Some(global) = (unsafe { context_ref(ctx) }) else {
            return ptr::null_mut();
        };
        if js_class.is_null() {
            let object = unsafe { qjs::JS_NewObject(raw_context(global)) };
            if unsafe { qjs::JS_IsException(object) } {
                ptr::null_mut()
            } else {
                tracked_value(global, object)
            }
        } else {
            unsafe { Arc::increment_strong_count(js_class) };
            let class = unsafe { Arc::from_raw(js_class) };
            create_class_object(ctx, class, data)
        }
    })
}

/// Install static callbacks and private-data identity on the built-in global.
/// QuickJS cannot replace that object's native class, so dynamic exotic
/// callbacks are limited to objects created with `JSObjectMake`.
pub(crate) unsafe fn install_global_class(ctx: JSContextRef, class: JSClassRef) -> bool {
    if class.is_null() {
        return true;
    }
    let Some(global) = (unsafe { context_ref(ctx) }) else {
        return false;
    };
    let raw_ctx = raw_context(global);
    let object = unsafe { qjs::JS_GetGlobalObject(raw_ctx) };
    if unsafe { qjs::JS_IsException(object) } {
        return false;
    }
    let handle = tracked_value(global, object);
    unsafe { Arc::increment_strong_count(class) };
    let class = unsafe { Arc::from_raw(class) };
    let available = CLASS_CONTEXTS.with(|contexts| {
        contexts
            .borrow()
            .iter()
            .find(|(candidate, _)| *candidate == raw_ctx as usize)
            .is_none_or(|(_, data)| data.global_class.is_none() && !data.closing)
    });
    if !available || !install_statics(ctx, raw_ctx, object, &class) {
        return false;
    }
    if !class.definition.privateData.is_null()
        && !unsafe {
            crate::javascript_java::JSObjectSetPrivate(handle, class.definition.privateData)
        }
    {
        return false;
    }
    // Only a fully installed class participates in teardown/finalization.
    let installed = CLASS_CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        let index = contexts
            .iter()
            .position(|(candidate, _)| *candidate == raw_ctx as usize)
            .unwrap_or_else(|| {
                contexts.push((raw_ctx as usize, ContextClassData::default()));
                contexts.len() - 1
            });
        let data = &mut contexts[index].1;
        if data.global_class.is_some() || data.closing {
            return false;
        }
        data.global_class = Some((class.clone(), handle));
        true
    });
    if !installed {
        return false;
    }
    initialize_class(&class, ctx, handle);
    true
}

fn registered_class_record(object: JSObjectRef) -> Option<Arc<ClassObject>> {
    let value = unsafe { value_ref(object) }?;
    if unsafe { qjs::JS_VALUE_GET_TAG(value.raw) } != qjs::JS_TAG_OBJECT {
        return None;
    }
    let pointer = unsafe { qjs::JS_VALUE_GET_PTR(value.raw) } as usize;
    if pointer == 0 {
        return None;
    }
    CLASS_CONTEXTS.with(|contexts| {
        let contexts = contexts.borrow();
        let (_, data) = contexts
            .iter()
            .find(|(ctx, _)| *ctx == value.context as usize)?;
        data.objects
            .iter()
            .find(|(candidate, _)| *candidate == pointer)
            .map(|(_, record)| record.clone())
    })
}

pub(crate) fn object_is_of_class(object: JSObjectRef, js_class: JSClassRef) -> bool {
    if js_class.is_null() {
        return false;
    }
    let Some(record) = registered_class_record(object) else {
        return false;
    };
    let class_ptr = js_class.cast_const();
    let mut matches = false;
    parent_chain(&record.class, |candidate| {
        matches |= std::ptr::from_ref(candidate) == class_ptr;
    });
    matches
}

/// Private-data hooks for javascript_java.rs, without duplicating class state.
pub(crate) fn is_class_object(object: JSObjectRef) -> bool {
    registered_class_record(object).is_some()
}

pub(crate) fn private_data(object: JSObjectRef) -> *mut c_void {
    registered_class_record(object).map_or(ptr::null_mut(), |record| {
        // SAFETY: private data is an opaque pointer; access is synchronized by
        // QuickJS's single-threaded runtime use.
        unsafe { *record.private_data.get() }
    })
}

pub(crate) fn set_private_data(object: JSObjectRef, data: *mut c_void) -> bool {
    let Some(record) = registered_class_record(object) else {
        return false;
    };
    // SAFETY: the record remains live and private data is opaque.
    unsafe { *record.private_data.get() = data };
    true
}

/// Finalize class objects before the context drains its values. Registry access
/// remains available to JSObjectGetPrivate during each finalizer.
pub(crate) fn clear_class_data(global: &NeoJSGlobalContext) {
    let key = raw_context(global) as usize;
    // Prevent finalizers from registering new objects in a closing runtime.
    CLASS_CONTEXTS.with(|contexts| {
        if let Some((_, data)) = contexts
            .borrow_mut()
            .iter_mut()
            .find(|(candidate, _)| *candidate == key)
        {
            data.closing = true;
        }
    });
    let Some((records, global_class)) = CLASS_CONTEXTS.with(|contexts| {
        let contexts = contexts.borrow();
        let (_, data) = contexts.iter().find(|(candidate, _)| *candidate == key)?;
        Some((
            data.objects
                .iter()
                .map(|(_, record)| record.clone())
                .collect::<Vec<_>>(),
            data.global_class.clone(),
        ))
    }) else {
        return;
    };
    if let Some((class, handle)) = global_class {
        // Never hold the registry borrow across a host callback.
        finalize_class(&class, handle);
    }
    let records = Some(records);
    if let Some(records) = records {
        // Handles and opaque pointers remain valid until values are drained.
        // Do not hold the registry borrow across arbitrary native finalizers.
        for record in records {
            finalize_record(&record);
        }
    }
    CLASS_CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        if let Some(index) = contexts.iter().position(|(candidate, _)| *candidate == key) {
            contexts[index].1.closing = true;
            contexts.remove(index);
        }
    });
}
