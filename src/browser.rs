//! A small browser DOM hosted by QuickJS and backed by litehtml.
//!
//! The JavaScript side owns the object graph. Native elements are retained so
//! detached nodes and references held by a page remain valid until navigation.
#![cfg(all(feature = "html", feature = "javascript"))]

use crate::javascript::{JSGlobalContextRef, JSGlobalContextRelease, context_ref};
use crate::javascript_java::JSGlobalContextRetain;
use litehtml_sys as sys;
use rquickjs::function::{MutFn, Rest};
use rquickjs::{Array, Ctx, Function, Object, Persistent, Result, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

pub(crate) type Shared = Rc<RefCell<Browser>>;

#[derive(Default)]
pub(crate) struct Actions {
    pub dirty: bool,
    pub title: Option<String>,
    pub url: Option<String>,
    pub navigate: Option<String>,
    pub history: Option<i32>,
}

struct NativeElement {
    raw: *mut sys::lh_element_t,
    owner: *mut sys::lh_element_owner_t,
}
impl Drop for NativeElement {
    fn drop(&mut self) {
        // SAFETY: owner was returned by lh_element_ref and is released once.
        unsafe { sys::lh_element_unref(self.owner) };
    }
}

struct Node {
    object: Persistent<Object<'static>>,
    native: Option<NativeElement>,
    tag: String,
    text: String,
    attrs: Vec<(String, String)>,
}

struct Timer {
    due: Instant,
    interval: Option<Duration>,
}

pub(crate) struct Browser {
    view: crate::types::ULView,
    // Persistent JS objects in `nodes` must not outlive their owning context.
    context: JSGlobalContextRef,
    document: *mut sys::lh_document_t,
    root: u32,
    next_id: u32,
    next_timer_id: u32,
    nodes: HashMap<u32, Node>,
    pointers: HashMap<usize, u32>,
    timers: HashMap<u32, Timer>,
    actions: Actions,
    started: Instant,
    width: i32,
    height: i32,
    scroll_x: i32,
    scroll_y: i32,
    focused: Option<u32>,
}

impl Drop for Browser {
    fn drop(&mut self) {
        // SAFETY: the retained context remains live while all Persistent values
        // are released. Its reference is consumed exactly once afterwards.
        self.nodes.clear();
        unsafe { JSGlobalContextRelease(self.context) };
    }
}

impl Browser {
    pub(crate) fn install(ctx: JSGlobalContextRef, view: crate::types::ULView) -> Option<Shared> {
        // SAFETY: the View owns this context while it is being initialized.
        let global = unsafe { context_ref(ctx)? };
        // Keep this context alive until this Browser and every Persistent value
        // it owns are gone, including during reentrant View navigation.
        unsafe { JSGlobalContextRetain(ctx) };
        let shared = Rc::new(RefCell::new(Self {
            view,
            context: ctx,
            document: ptr::null_mut(),
            root: 0,
            next_id: 1,
            next_timer_id: 1,
            nodes: HashMap::new(),
            pointers: HashMap::new(),
            timers: HashMap::new(),
            actions: Actions::default(),
            started: Instant::now(),
            width: 0,
            height: 0,
            scroll_x: 0,
            scroll_y: 0,
            focused: None,
        }));
        let ok = global.context.with(|quick| {
            install_native(&quick, &shared).and_then(|()| {
                quick.eval::<(), _>(BOOTSTRAP)?;
                let document = quick.globals().get::<_, Object>("document")?;
                let node = Node {
                    object: Persistent::save(&quick, document),
                    native: None,
                    tag: "#document".into(),
                    text: String::new(),
                    attrs: Vec::new(),
                };
                shared.borrow_mut().nodes.insert(1, node);
                shared.borrow_mut().next_id = 2;
                Ok(())
            }).map_err(|error| {
                // Keep a useful diagnostic if an optional JS engine cannot initialize.
                crate::platform::log(1, &format!("Could not install browser DOM: {error}"));
                error
            }).is_ok()
        });
        ok.then_some(shared)
    }

    pub(crate) fn reset(&mut self) {
        // Offline navigations reuse the QuickJS context and its document object.
        // Release every native owner but preserve that JS document node.
        self.nodes.retain(|id, _| *id == 1);
        self.pointers.clear();
        self.timers.clear();
        self.document = ptr::null_mut();
        self.root = 0;
        self.focused = None;
        self.actions = Actions::default();
    }

    pub(crate) fn attach(&mut self, document: &mut crate::document::Document) {
        self.document = document.with_raw(|raw| raw);
        self.root = 0;
        // The JS document object is retained by the context, not the document.
        let _ = self.view;
        // A document is attached before any page script runs. Initialization is
        // completed lazily by attach_js, which has access to the QuickJS Ctx.
    }

    pub(crate) fn attach_js(&mut self, ctx: &Ctx<'_>) -> Result<()> {
        if self.root == 0 && !self.document.is_null() {
            // SAFETY: document is live until View::load replaces it after reset.
            let raw = unsafe { sys::lh_document_root(self.document) };
            if !raw.is_null() {
                let root = wrap_native(ctx, self, raw)?;
                let document = self.nodes.get(&1).expect("document node").object.clone().restore(ctx)?;
                document.set("__root", root)?;
                link_children(ctx, self, 1, &[root])?;
                self.root = root;
            }
        }
        Ok(())
    }

    pub(crate) fn viewport(&mut self, width: u32, height: u32, x: i32, y: i32) {
        self.width = width as i32;
        self.height = height as i32;
        self.scroll_x = x;
        self.scroll_y = y;
    }

    pub(crate) fn take_actions(&mut self) -> Actions {
        std::mem::take(&mut self.actions)
    }

    pub(crate) fn run_timers(ctx: &Ctx<'_>, shared: &Shared) -> Result<()> {
        let now = Instant::now();
        let fire = ctx.globals().get::<_, Function>("__neo_fire")?;
        let ready = {
            let mut browser = shared.borrow_mut();
            let mut ready = Vec::new();
            for (&id, timer) in &mut browser.timers {
                if timer.due <= now {
                    ready.push(id);
                    if let Some(interval) = timer.interval {
                        timer.due = now + interval;
                    }
                }
            }
            ready.sort_unstable();
            for &id in &ready {
                if browser.timers.get(&id).is_some_and(|timer| timer.interval.is_none()) {
                    browser.timers.remove(&id);
                }
            }
            ready
        };
        // Do not hold a RefCell borrow across arbitrary page JavaScript.
        for id in ready.into_iter().take(128) {
            let _ = fire.call::<_, ()>((id,));
        }
        Ok(())
    }

    pub(crate) fn ready(ctx: &Ctx<'_>) -> Result<()> {
        ctx.globals().get::<_, Function>("__neo_ready")?.call(())
    }

    pub(crate) fn hit_test(&mut self, ctx: &Ctx<'_>, x: i32, y: i32) -> Result<u32> {
        if self.document.is_null() { return Ok(1); }
        // SAFETY: the document is live for this input dispatch.
        let raw = unsafe { sys::lh_document_get_element_by_point(self.document, (x + self.scroll_x) as f32, (y + self.scroll_y) as f32, x as f32, y as f32) };
        if raw.is_null() { return Ok(1); }
        wrap_native(ctx, self, raw)
    }

    pub(crate) fn focused(&self) -> u32 { self.focused.unwrap_or(1) }

    pub(crate) fn event<'js>(ctx: &Ctx<'js>, _shared: &Shared, id: u32, name: &str, props: Object<'js>) -> Result<bool> {
        let function = ctx.globals().get::<_, Function>("__neo_event")?;
        function.call((id, name, props))
    }
}

fn state(weak: &Weak<RefCell<Browser>>) -> Result<Shared> {
    weak.upgrade().ok_or(rquickjs::Error::Exception)
}

fn string<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> Result<String> {
    if let Some(text) = value.as_string() {
        return text.to_string();
    }
    let convert = ctx.globals().get::<_, Function>("String")?;
    let text = convert.call::<_, rquickjs::String>((value.clone(),))?;
    text.to_string()
}

fn arg_string<'js>(ctx: &Ctx<'js>, args: &Rest<Value<'js>>, index: usize) -> Result<String> {
    args.0.get(index).map_or_else(|| Ok(String::new()), |v| string(ctx, v))
}

fn id_arg(args: &Rest<Value<'_>>, index: usize) -> u32 {
    args.0.get(index).and_then(Value::as_number).unwrap_or(0.0) as u32
}

fn object<'js>(ctx: &Ctx<'js>, node: &Node) -> Result<Object<'js>> {
    node.object.clone().restore(ctx)
}

fn make_node(ctx: &Ctx<'_>, browser: &mut Browser, kind: u32, tag: String, text: String,
             native: Option<NativeElement>, attrs: Vec<(String, String)>) -> Result<u32> {
    let id = browser.next_id;
    browser.next_id = browser.next_id.wrapping_add(1).max(2);
    let make = ctx.globals().get::<_, Function>("__neo_make")?;
    let object = make.call::<_, Object>((kind, tag.clone(), text.clone(), id))?;
    let persistent = Persistent::save(ctx, object);
    if let Some(native) = &native {
        browser.pointers.insert(native.raw as usize, id);
    }
    browser.nodes.insert(id, Node { object: persistent, native, tag, text, attrs });
    Ok(id)
}

fn wrap_native(ctx: &Ctx<'_>, browser: &mut Browser, raw: *mut sys::lh_element_t) -> Result<u32> {
    if raw.is_null() {
        return Ok(0);
    }
    if let Some(&id) = browser.pointers.get(&(raw as usize)) {
        return Ok(id);
    }
    let (tag, text, attrs) = native_info(raw);
    let kind = if tag == "#comment" { 8 } else if unsafe { sys::lh_element_is_text(raw) } != 0 { 3 } else { 1 };
    // SAFETY: raw belongs to the live document and is retained independently.
    let owner = unsafe { sys::lh_element_ref(raw) };
    if owner.is_null() {
        return Err(rquickjs::Error::Exception);
    }
    let id = make_node(ctx, browser, kind, tag, text, Some(NativeElement { raw, owner }), attrs)?;
    let mut children = Vec::new();
    // SAFETY: the owner above keeps raw alive during traversal.
    let count = unsafe { sys::lh_element_children_count(raw) };
    for index in 0..count {
        let child = unsafe { sys::lh_element_child_at(raw, index) };
        if !child.is_null() {
            children.push(wrap_native(ctx, browser, child)?);
        }
    }
    link_children(ctx, browser, id, &children)?;
    Ok(id)
}

fn link_children(ctx: &Ctx<'_>, browser: &mut Browser, parent: u32, children: &[u32]) -> Result<()> {
    let array = Array::new(ctx.clone())?;
    let parent_object = if parent == 1 {
        Some(browser.nodes.get(&1).expect("document node").object.clone().restore(ctx)?)
    } else {
        browser.nodes.get(&parent).map(|node| object(ctx, node)).transpose()?
    };
    for (index, &child) in children.iter().enumerate() {
        let node = browser.nodes.get(&child).ok_or(rquickjs::Error::Exception)?;
        let child_object = object(ctx, node)?;
        if let Some(parent) = &parent_object {
            child_object.set("__parent", parent.clone())?;
        }
        array.set(index, child_object)?;
    }
    if let Some(parent) = parent_object {
        parent.set("__children", array)?;
    }
    Ok(())
}

unsafe extern "C" fn collect_string(ctx: *mut c_void, text: *const c_char) {
    if !text.is_null() {
        // SAFETY: callback arguments are valid for the duration of the call.
        unsafe { &mut *ctx.cast::<String>() }.push_str(&unsafe { CStr::from_ptr(text) }.to_string_lossy());
    }
}
unsafe extern "C" fn collect_attribute(ctx: *mut c_void, name: *const c_char, value: *const c_char) {
    if !name.is_null() && !value.is_null() {
        // SAFETY: callback arguments are valid for the duration of the call.
        unsafe { &mut *ctx.cast::<Vec<(String, String)>>() }.push((
            unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned(),
            unsafe { CStr::from_ptr(value) }.to_string_lossy().into_owned(),
        ));
    }
}
unsafe extern "C" fn collect_element(ctx: *mut c_void, raw: *mut sys::lh_element_t) {
    if !raw.is_null() {
        unsafe { &mut *ctx.cast::<Vec<*mut sys::lh_element_t>>() }.push(raw);
    }
}

fn native_info(raw: *mut sys::lh_element_t) -> (String, String, Vec<(String, String)>) {
    let mut tag = String::new();
    let mut text = String::new();
    let mut attrs = Vec::new();
    // SAFETY: all callbacks copy their borrowed strings before returning.
    unsafe {
        sys::lh_element_get_tag_name(raw, Some(collect_string), (&mut tag as *mut String).cast());
        sys::lh_element_get_text(raw, Some(collect_string), (&mut text as *mut String).cast());
        sys::lh_element_get_attributes(raw, Some(collect_attribute), (&mut attrs as *mut Vec<(String, String)>).cast());
    }
    (tag, text, attrs)
}

fn raw_for(browser: &Browser, id: u32) -> *mut sys::lh_element_t {
    if id == 1 { return ptr::null_mut(); }
    browser.nodes.get(&id).and_then(|node| node.native.as_ref()).map_or(ptr::null_mut(), |node| node.raw)
}

fn refresh(browser: &Browser) {
    if !browser.document.is_null() {
        // SAFETY: the document is not replaced while a native DOM operation runs.
        unsafe { sys::lh_document_refresh_styles(browser.document) };
    }
}

fn replace_children<'js>(ctx: &Ctx<'js>, browser: &mut Browser, parent: u32, html: String, ids: Option<Vec<u32>>) -> Result<Array<'js>> {
    let raw = raw_for(browser, parent);
    let children = if !raw.is_null() && !browser.document.is_null() {
        let c_html = CString::new(html.replace('\0', "\u{fffd}")).map_err(|_| rquickjs::Error::Exception)?;
        // SAFETY: the parent belongs to this document and HTML is NUL terminated.
        unsafe { sys::lh_document_append_children_from_string(browser.document, raw, c_html.as_ptr(), 1) };
        let count = unsafe { sys::lh_element_children_count(raw) };
        let mut result = Vec::new();
        for index in 0..count {
            let index = index as usize;
            let child = unsafe { sys::lh_element_child_at(raw, index as i32) };
            if let Some(id) = ids.as_ref().and_then(|ids| ids.get(index).copied()) {
                if browser.nodes.contains_key(&id) {
                    rebind(ctx, browser, id, child)?;
                    result.push(id);
                    continue;
                }
            }
            result.push(wrap_native(ctx, browser, child)?);
        }
        result
    } else {
        ids.unwrap_or_default()
    };
    link_children(ctx, browser, parent, &children)?;
    refresh(browser);
    browser.actions.dirty = true;
    if parent != 1 {
        let _ = &browser.view;
    }
    let array = Array::new(ctx.clone())?;
    for (index, child) in children.into_iter().enumerate() {
        let node = browser.nodes.get(&child).ok_or(rquickjs::Error::Exception)?;
        array.set(index, object(ctx, node)?)?;
    }
    Ok(array)
}

fn rebind(ctx: &Ctx<'_>, browser: &mut Browser, id: u32, raw: *mut sys::lh_element_t) -> Result<()> {
    if raw.is_null() { return Ok(()); }
    if let Some(old) = browser.pointers.remove(&(raw as usize)) {
        if old != id && !browser.nodes.contains_key(&id) { return Ok(()); }
    }
    // SAFETY: raw is a child of the live document.
    let owner = unsafe { sys::lh_element_ref(raw) };
    if owner.is_null() { return Err(rquickjs::Error::Exception); }
    let (tag, text, attrs) = native_info(raw);
    if let Some(node) = browser.nodes.get_mut(&id) {
        node.native = Some(NativeElement { raw, owner });
        node.tag = tag;
        node.text = text;
        node.attrs = attrs;
    }
    browser.pointers.insert(raw as usize, id);
    let children = if let Some(node) = browser.nodes.get(&id) {
        let object = object(ctx, node)?;
        object.get::<_, Array>("__children")?.iter::<Object>().filter_map(|v| v.ok())
            .filter_map(|v| v.get::<_, u32>("__id").ok()).collect::<Vec<_>>()
    } else { Vec::new() };
    for (index, child) in children.into_iter().enumerate() {
        let raw = unsafe { sys::lh_element_child_at(raw, index as i32) };
        rebind(ctx, browser, child, raw)?;
    }
    Ok(())
}

fn function<'js>(ctx: &Ctx<'js>, weak: &Weak<RefCell<Browser>>, name: &str,
    callback: impl Fn(Ctx<'js>, &Shared, Rest<Value<'js>>) -> Result<Value<'js>> + 'js) -> Result<()> {
    let weak = weak.clone();
    let function = Function::new(ctx.clone(), MutFn::new(move |ctx: Ctx<'js>, args: Rest<Value<'js>>| -> Result<Value<'js>> {
        let shared = state(&weak)?;
        callback(ctx, &shared, args)
    }))?;
    let native = ctx.globals().get::<_, Object>("__neo")?;
    native.set(name, function)?;
    Ok(())
}

macro_rules! native {
    ($ctx:expr, $weak:expr, $name:expr, $body:expr) => {
        function($ctx, $weak, $name, $body)?
    };
}

fn install_native(ctx: &Ctx<'_>, shared: &Shared) -> Result<()> {
    let weak = Rc::downgrade(shared);
    ctx.globals().set("__neo", Object::new(ctx.clone())?)?;
    native!(ctx, &weak, "create", |ctx, shared, args| {
        let kind = id_arg(&args, 0);
        let tag = arg_string(&ctx, &args, 1)?;
        let text = arg_string(&ctx, &args, 2)?;
        let id = make_node(&ctx, &mut shared.borrow_mut(), kind, tag, text, None, Vec::new())?;
        let browser = shared.borrow();
        Ok(object(&ctx, browser.nodes.get(&id).unwrap())?.into_value())
    });
    native!(ctx, &weak, "children", |ctx, shared, args| {
        let browser = shared.borrow();
        let node = browser.nodes.get(&id_arg(&args, 0)).ok_or(rquickjs::Error::Exception)?;
        let object = object(&ctx, node)?;
        Ok(object.get::<_, Array>("__children")?.into_value())
    });
    native!(ctx, &weak, "attr", |ctx, shared, args| {
        let browser = shared.borrow();
        let id = id_arg(&args, 0);
        let name = arg_string(&ctx, &args, 1)?.to_ascii_lowercase();
        let node = browser.nodes.get(&id).ok_or(rquickjs::Error::Exception)?;
        if let Some(native) = &node.native {
            let name = CString::new(name).map_err(|_| rquickjs::Error::Exception)?;
            let mut value = None;
            unsafe extern "C" fn optional(ctx: *mut c_void, text: *const c_char) {
                if !text.is_null() { unsafe { *ctx.cast::<Option<String>>() = Some(CStr::from_ptr(text).to_string_lossy().into_owned()) }; }
            }
            // SAFETY: the callback copies the borrowed attribute.
            unsafe { sys::lh_element_get_attribute(native.raw, name.as_ptr(), Some(optional), (&mut value as *mut Option<String>).cast()) };
            Ok(value.into_js(&ctx)?)
        } else {
            Ok(node.attrs.iter().find(|(key, _)| *key == name).map(|(_, value)| value.clone()).into_js(&ctx)?)
        }
    });
    native!(ctx, &weak, "setAttr", |ctx, shared, args| {
        let id = id_arg(&args, 0);
        let name = arg_string(&ctx, &args, 1)?.to_ascii_lowercase();
        let value = arg_string(&ctx, &args, 2)?;
        let mut browser = shared.borrow_mut();
        let raw = raw_for(&browser, id);
        let remove = args.0.get(3).and_then(Value::as_bool).unwrap_or(false);
        if !raw.is_null() {
            let c_name = CString::new(name.clone()).map_err(|_| rquickjs::Error::Exception)?;
            if remove {
                unsafe { sys::lh_element_remove_attribute(raw, c_name.as_ptr()) };
            } else {
                let c_value = CString::new(value.clone()).map_err(|_| rquickjs::Error::Exception)?;
                unsafe { sys::lh_element_set_attribute(raw, c_name.as_ptr(), c_value.as_ptr()) };
            }
        }
        if let Some(node) = browser.nodes.get_mut(&id) {
            node.attrs.retain(|(key, _)| key != &name);
            if !remove { node.attrs.push((name, value)); }
        }
        refresh(&browser);
        browser.actions.dirty = true;
        Ok(Value::new_undefined(ctx))
    });
    native!(ctx, &weak, "attrs", |ctx, shared, args| {
        let browser = shared.borrow();
        let node = browser.nodes.get(&id_arg(&args, 0)).ok_or(rquickjs::Error::Exception)?;
        let attrs = if let Some(native) = &node.native {
            let mut attrs = Vec::new();
            unsafe { sys::lh_element_get_attributes(native.raw, Some(collect_attribute), (&mut attrs as *mut Vec<(String, String)>).cast()) };
            attrs
        } else { node.attrs.clone() };
        let array = Array::new(ctx.clone())?;
        for (index, (name, value)) in attrs.into_iter().enumerate() {
            let pair = Array::new(ctx.clone())?;
            pair.set(0, name)?;
            pair.set(1, value)?;
            array.set(index, pair)?;
        }
        Ok(array.into_value())
    });
    native!(ctx, &weak, "text", |ctx, shared, args| {
        let browser = shared.borrow();
        let node = browser.nodes.get(&id_arg(&args, 0)).ok_or(rquickjs::Error::Exception)?;
        if let Some(native) = &node.native {
            let mut text = String::new();
            // SAFETY: the callback copies its borrowed UTF-8 string.
            unsafe { sys::lh_element_get_text(native.raw, Some(collect_string), (&mut text as *mut String).cast()) };
            Ok(text.into_js(&ctx)?)
        } else {
            Ok(node.text.clone().into_js(&ctx)?)
        }
    });
    native!(ctx, &weak, "html", |ctx, shared, args| {
        let id = id_arg(&args, 0);
        let html = arg_string(&ctx, &args, 1)?;
        let ids = args.0.get(2).and_then(|value| value.as_array()).map(|array| {
            array.iter::<u32>().filter_map(|v| v.ok()).collect::<Vec<_>>()
        });
        let array = replace_children(&ctx, &mut shared.borrow_mut(), id, html, ids)?;
        Ok(array.into_value())
    });
    native!(ctx, &weak, "select", |ctx, shared, args| {
        let id = id_arg(&args, 0);
        let selector = CString::new(arg_string(&ctx, &args, 1)?).map_err(|_| rquickjs::Error::Exception)?;
        let all = args.0.get(2).and_then(Value::as_bool).unwrap_or(false);
        let browser = shared.borrow();
        let raw = if id == 1 { unsafe { sys::lh_document_root(browser.document) } } else { raw_for(&browser, id) };
        let mut found = Vec::new();
        if !raw.is_null() {
            if all {
                unsafe { sys::lh_element_select_all(raw, selector.as_ptr(), Some(collect_element), (&mut found as *mut Vec<*mut sys::lh_element_t>).cast()) };
            } else {
                let one = unsafe { sys::lh_element_select_one(raw, selector.as_ptr()) };
                if !one.is_null() { found.push(one); }
            }
        }
        drop(browser);
        let mut browser = shared.borrow_mut();
        let array = Array::new(ctx.clone())?;
        for (index, raw) in found.into_iter().enumerate() {
            let id = wrap_native(&ctx, &mut browser, raw)?;
            array.set(index, object(&ctx, browser.nodes.get(&id).unwrap())?)?;
            if !all { break; }
        }
        Ok(array.into_value())
    });
    native!(ctx, &weak, "matches", |ctx, shared, args| {
        let browser = shared.borrow();
        let raw = raw_for(&browser, id_arg(&args, 0));
        let selector = CString::new(arg_string(&ctx, &args, 1)?).map_err(|_| rquickjs::Error::Exception)?;
        if raw.is_null() { return Ok(false.into_js(&ctx)?); }
        let found = unsafe { sys::lh_element_select_one(raw, selector.as_ptr()) };
        Ok((found == raw).into_js(&ctx)?)
    });
    native!(ctx, &weak, "point", |ctx, shared, args| {
        let browser = shared.borrow();
        let x = args.0.get(0).and_then(Value::as_number).unwrap_or(0.0) as f32;
        let y = args.0.get(1).and_then(Value::as_number).unwrap_or(0.0) as f32;
        let raw = if browser.document.is_null() { ptr::null_mut() } else { unsafe { sys::lh_document_get_element_by_point(browser.document, x + browser.scroll_x as f32, y + browser.scroll_y as f32, x, y) } };
        if raw.is_null() { return Ok(Value::new_null(ctx)); }
        drop(browser);
        let mut browser = shared.borrow_mut();
        let id = wrap_native(&ctx, &mut browser, raw)?;
        Ok(object(&ctx, browser.nodes.get(&id).unwrap())?.into_value())
    });
    native!(ctx, &weak, "rect", |ctx, shared, args| {
        let browser = shared.borrow();
        let raw = raw_for(&browser, id_arg(&args, 0));
        let mut rect = sys::lh_position_t { x: 0.0, y: 0.0, width: 0.0, height: 0.0 };
        if !raw.is_null() { unsafe { sys::lh_element_get_placement(raw, &mut rect) }; }
        Ok(vec![rect.x as f64 - browser.scroll_x as f64, rect.y as f64 - browser.scroll_y as f64, rect.width as f64, rect.height as f64].into_js(&ctx)?)
    });
    native!(ctx, &weak, "style", |ctx, shared, args| {
        let browser = shared.borrow();
        let raw = raw_for(&browser, id_arg(&args, 0));
        let property = CString::new(arg_string(&ctx, &args, 1)?).map_err(|_| rquickjs::Error::Exception)?;
        let mut value = String::new();
        if !raw.is_null() { unsafe { sys::lh_element_get_computed_style(raw, property.as_ptr(), Some(collect_string), (&mut value as *mut String).cast()) }; }
        Ok(value.into_js(&ctx)?)
    });
    native!(ctx, &weak, "title", |ctx, shared, args| {
        let value = arg_string(&ctx, &args, 0)?;
        shared.borrow_mut().actions.title = Some(value.clone());
        Ok(value.into_js(&ctx)?)
    });
    native!(ctx, &weak, "dirty", |ctx, shared, _args| {
        shared.borrow_mut().actions.dirty = true;
        Ok(Value::new_undefined(ctx))
    });
    native!(ctx, &weak, "url", |ctx, shared, args| {
        if let Some(value) = args.0.first() {
            shared.borrow_mut().actions.navigate = Some(string(&ctx, value)?);
        }
        Ok(Value::new_undefined(ctx))
    });
    native!(ctx, &weak, "setUrl", |ctx, shared, args| {
        shared.borrow_mut().actions.url = Some(arg_string(&ctx, &args, 0)?);
        Ok(Value::new_undefined(ctx))
    });
    native!(ctx, &weak, "history", |ctx, shared, args| {
        shared.borrow_mut().actions.history = Some(id_arg(&args, 0) as i32);
        Ok(Value::new_undefined(ctx))
    });
    native!(ctx, &weak, "focus", |ctx, shared, args| {
        let id = id_arg(&args, 0);
        shared.borrow_mut().focused = (id != 0).then_some(id);
        Ok(Value::new_undefined(ctx))
    });
    native!(ctx, &weak, "focused", |ctx, shared, _args| {
        let browser = shared.borrow();
        let Some(id) = browser.focused else { return Ok(Value::new_null(ctx)); };
        Ok(browser.nodes.get(&id).map(|node| object(&ctx, node)).transpose()?.into_js(&ctx)?)
    });
    native!(ctx, &weak, "viewport", |ctx, shared, _args| {
        let browser = shared.borrow();
        Ok(vec![browser.width, browser.height, browser.scroll_x, browser.scroll_y].into_js(&ctx)?)
    });
    native!(ctx, &weak, "schedule", |ctx, shared, args| {
        let ms = args.0.get(0).and_then(Value::as_number).unwrap_or(0.0);
        let ms = if ms.is_finite() { ms.clamp(0.0, 2_147_483_647.0) } else { 0.0 };
        let repeat = args.0.get(1).and_then(Value::as_bool).unwrap_or(false);
        let mut browser = shared.borrow_mut();
        let id = browser.next_timer_id;
        browser.next_timer_id = browser.next_timer_id.wrapping_add(1).max(1);
        let delay = Duration::from_secs_f64(ms / 1000.0);
        let interval = repeat.then_some(delay);
        browser.timers.insert(id, Timer { due: Instant::now() + delay, interval });
        Ok(id.into_js(&ctx)?)
    });
    native!(ctx, &weak, "cancel", |ctx, shared, args| {
        shared.borrow_mut().timers.remove(&id_arg(&args, 0));
        Ok(Value::new_undefined(ctx))
    });
    native!(ctx, &weak, "now", |ctx, shared, _args| {
        let elapsed = shared.borrow().started.elapsed();
        Ok(elapsed.as_secs_f64().mul_add(1000.0, 0.0).into_js(&ctx)?)
    });
    native!(ctx, &weak, "log", |ctx, shared, args| {
        let level = id_arg(&args, 0) as i32;
        let message = arg_string(&ctx, &args, 1)?;
        let view = shared.borrow().view;
        crate::view::browser_log(view, level, &message);
        Ok(Value::new_undefined(ctx))
    });
    native!(ctx, &weak, "encode", |ctx, _shared, args| {
        Ok(arg_string(&ctx, &args, 0)?.into_bytes().into_js(&ctx)?)
    });
    native!(ctx, &weak, "decode", |ctx, _shared, args| {
        let bytes = args.0.first().map(|v| Vec::<u8>::from_js(&ctx, v.clone())).transpose()?.unwrap_or_default();
        Ok(String::from_utf8_lossy(&bytes).into_owned().into_js(&ctx)?)
    });
    native!(ctx, &weak, "atob", |ctx, _shared, args| {
        let input = arg_string(&ctx, &args, 0)?;
        let bytes = decode_base64(input.as_bytes()).ok_or(rquickjs::Error::Exception)?;
        Ok(bytes.into_js(&ctx)?)
    });
    native!(ctx, &weak, "btoa", |ctx, _shared, args| {
        let bytes = args.0.first().map(|v| Vec::<u8>::from_js(&ctx, v.clone())).transpose()?.unwrap_or_default();
        Ok(encode_base64(&bytes).into_js(&ctx)?)
    });
    Ok(())
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (chunk.get(1).copied().unwrap_or(0) as u32) << 8 | chunk.get(2).copied().unwrap_or(0) as u32;
        for index in 0..4 {
            result.push(if index > chunk.len() { '=' } else { TABLE[((n >> (18 - index * 6)) & 63) as usize] as char });
        }
    }
    result
}

fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    let mut table = [255u8; 256];
    for (index, byte) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().enumerate() { table[*byte as usize] = index as u8; }
    let input: Vec<u8> = input.iter().copied().filter(|byte| !byte.is_ascii_whitespace()).collect();
    if input.len() % 4 != 0 { return None; }
    let mut result = Vec::new();
    for chunk in input.chunks(4) {
        let padding = chunk.iter().rev().take_while(|&&b| b == b'=').count();
        if padding > 2 || chunk[..4 - padding].contains(&b'=') { return None; }
        let mut value = 0u32;
        for &byte in chunk { value = value << 6 | if byte == b'=' { 0 } else { table[byte as usize] as u32 }; }
        if chunk[..4 - padding].iter().any(|&byte| table[byte as usize] == 255) { return None; }
        result.push((value >> 16) as u8);
        if padding < 2 { result.push((value >> 8) as u8); }
        if padding == 0 { result.push(value as u8); }
    }
    Some(result)
}

use rquickjs::{FromJs, IntoJs};

const BOOTSTRAP: &str = include_str!("browser_bootstrap.js");
