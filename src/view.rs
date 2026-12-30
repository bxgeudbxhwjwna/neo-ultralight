//! Renderer, browsing-session, and View C API.
//!
//! The default document backend uses litehtml for layout and tiny-skia for CPU
//! rasterization. Disabling `html` retains a deliberately small block-layout
//! fallback; it is not a complete HTML/CSS engine. JavaScript is supplied by an
//! optional public hook rather than by a dependency on the `javascript` module.
use crate::bitmap::BitmapSurface;
use crate::config::{Config, ViewConfig};
use crate::events::KeyEvent;
use crate::string::{owned_string, string};
use crate::types::*;
use core::ffi::{c_char, c_void};
use std::collections::{HashMap, VecDeque};
use std::ptr;
use std::time::Instant;

const MAIN_FRAME_ID: u64 = 1;
const COLOR_SCHEME_AUTO: i32 = 0;
const COLOR_SCHEME_LIGHT: i32 = 1;
const COLOR_SCHEME_DARK: i32 = 2;

struct Callback {
    function: *const c_void,
    user_data: *mut c_void,
    destroy: ULUserDataDestroyCallback,
}

#[derive(Clone, Copy)]
struct CallbackCall {
    function: *const c_void,
    user_data: *mut c_void,
}

impl Callback {
    const fn empty() -> Self {
        Self {
            function: ptr::null(),
            user_data: ptr::null_mut(),
            destroy: None,
        }
    }

    fn set(
        &mut self,
        function: *const c_void,
        user_data: *mut c_void,
        destroy: ULUserDataDestroyCallback,
    ) -> Option<Self> {
        Some(std::mem::replace(
            self,
            Self {
                function,
                user_data,
                destroy,
            },
        ))
    }

    fn call(&self) -> Option<CallbackCall> {
        (!self.function.is_null()).then_some(CallbackCall {
            function: self.function,
            user_data: self.user_data,
        })
    }

    fn drop_data(&mut self) {
        if let Some(destroy) = self.destroy.take() {
            // SAFETY: The callback registration transfers one user-data owner.
            unsafe { destroy(self.user_data) };
        }
    }
}

impl Drop for Callback {
    fn drop(&mut self) {
        self.drop_data();
    }
}

// The embedder must only execute callbacks on the renderer thread. Erasing a
// C function pointer does not otherwise change its ownership or ABI.
unsafe impl Send for Callback {}

type LoadCallback = unsafe extern "C" fn(*mut c_void, ULView, u64, bool, ULString);
type TextCallback = unsafe extern "C" fn(*mut c_void, ULView, ULString);
type ViewCallback = unsafe extern "C" fn(*mut c_void, ULView);
type SettledCallback = unsafe extern "C" fn(*mut c_void, ULView, ULString);
type CursorCallback = unsafe extern "C" fn(*mut c_void, ULView, i32);
type EditableCallback = unsafe extern "C" fn(*mut c_void, ULView, i32);
type ConsoleCallback =
    unsafe extern "C" fn(*mut c_void, ULView, i32, i32, ULString, u32, u32, ULString);
type ChildViewCallback =
    unsafe extern "C" fn(*mut c_void, ULView, ULString, ULString, bool, ULIntRect) -> ULView;
type InspectorViewCallback = unsafe extern "C" fn(*mut c_void, ULView, bool, ULString) -> ULView;
type FailLoadingCallback =
    unsafe extern "C" fn(*mut c_void, ULView, u64, bool, ULString, ULString, ULString, i32);
type DownloadNextIdCallback = unsafe extern "C" fn(*mut c_void, ULView) -> u32;
type DownloadRequestCallback = unsafe extern "C" fn(*mut c_void, ULView, u32, ULString) -> bool;
type DownloadBeginCallback =
    unsafe extern "C" fn(*mut c_void, ULView, u32, ULString, ULString, i64);
type DownloadDataCallback = unsafe extern "C" fn(*mut c_void, ULView, u32, ULBuffer);
type DownloadIdCallback = unsafe extern "C" fn(*mut c_void, ULView, u32);
type NetworkRequestCallback = unsafe extern "C" fn(*mut c_void, ULView, ULString) -> bool;

/// Optional integration point for an embedder-provided JavaScript evaluator.
/// By default the built-in QuickJS context is used when that feature is enabled.
pub type JavaScriptHook = fn(&mut View, &str) -> Result<String, String>;

struct PostedTask {
    function: Option<unsafe extern "C" fn(*mut c_void)>,
    user_data: *mut c_void,
    destroy: ULUserDataDestroyCallback,
    not_before: Option<Instant>,
}

unsafe impl Send for PostedTask {}

pub struct Renderer {
    pub config: Config,
    views: Vec<ULView>,
    default_session: Box<Session>,
    tasks: std::sync::Mutex<VecDeque<PostedTask>>,
    refresh_rates: HashMap<u32, f64>,
    custom_clocks: HashMap<u32, bool>,
    system_color_scheme: i32,
    destroy_pending: bool,
    destroying: bool,
    operation_depth: u32,
}

impl Renderer {
    fn new(config: Config) -> Self {
        let cache_path = config.cache_path.clone();
        Self {
            config,
            views: Vec::new(),
            default_session: Box::new(Session::new("default".into(), true, cache_path, false)),
            tasks: std::sync::Mutex::new(VecDeque::new()),
            refresh_rates: HashMap::new(),
            custom_clocks: HashMap::new(),
            system_color_scheme: COLOR_SCHEME_LIGHT,
            destroy_pending: false,
            destroying: false,
            operation_depth: 0,
        }
    }

    fn render(this: ULRenderer, only: Option<&[ULView]>) {
        // Re-read the child list after every paint. GPUDriver/logger callbacks
        // may destroy this View, a sibling, or the Renderer itself.
        let mut index = 0;
        loop {
            let Some(renderer) = (unsafe { this.as_ref() }) else {
                return;
            };
            if renderer.destroy_pending {
                return;
            }
            let Some(&view) = renderer.views.get(index) else {
                return;
            };
            if view.is_null() || only.is_some_and(|views| !views.contains(&view)) {
                index += 1;
                continue;
            }
            // A removed View keeps the current list index; a live one advances.
            let before = view;
            View::paint(view);
            if unsafe { this.as_ref() }.is_some_and(|renderer| {
                renderer
                    .views
                    .get(index)
                    .is_some_and(|entry| *entry == before)
            }) {
                index += 1;
            }
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // Destroying a Renderer also destroys its outstanding child views.
        // View::drop removes each entry from `views` in-place.
        while let Some(view) = self.views.first().copied() {
            if view.is_null() {
                self.views.remove(0);
                continue;
            }
            // SAFETY: Every non-null entry was allocated by ulCreateView.
            unsafe { drop(Box::from_raw(view)) };
        }
        // Never invoke host destructors while holding the queue lock: a
        // destructor may post another task. Drain repeatedly so those tasks
        // also release their user data before the Renderer allocation dies.
        loop {
            let tasks = self
                .tasks
                .lock()
                .map(|mut tasks| tasks.drain(..).collect::<Vec<_>>());
            match tasks {
                Ok(tasks) if tasks.is_empty() => break,
                Ok(tasks) => {
                    for mut task in tasks {
                        if let Some(destroy) = task.destroy.take() {
                            // SAFETY: An abandoned task still owns its user data.
                            unsafe { destroy(task.user_data) };
                        }
                    }
                }
                Err(_) => break,
            }
        }
    }
}

pub struct Session {
    pub is_persistent: bool,
    pub id: u64,
    pub name: String,
    pub disk_path: String,
    owned: bool,
    borrowed_name: ULString,
    borrowed_path: ULString,
}

impl Session {
    fn new(name: String, is_persistent: bool, cache_path: String, owned: bool) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let disk_path = if is_persistent && !cache_path.is_empty() {
            std::path::Path::new(&cache_path)
                .join(&name)
                .to_string_lossy()
                .into_owned()
        } else {
            String::new()
        };
        Self {
            is_persistent,
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            name,
            disk_path,
            owned,
            borrowed_name: ptr::null_mut(),
            borrowed_path: ptr::null_mut(),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: These strings are allocated and owned by this Session.
        unsafe {
            crate::string::ulDestroyString(self.borrowed_name);
            crate::string::ulDestroyString(self.borrowed_path);
        }
    }
}

#[derive(Clone)]
enum PageSource {
    Html { html: std::sync::Arc<str>, base_url: String },
    #[cfg(any(feature = "http", feature = "https"))]
    Network(String),
}

impl PageSource {
    fn html(html: String, base_url: String) -> Self {
        Self::Html { html: html.into(), base_url }
    }

    fn url(&self) -> &str {
        match self {
            Self::Html { base_url, .. } => base_url,
            #[cfg(any(feature = "http", feature = "https"))]
            Self::Network(url) => url,
        }
    }

    #[cfg(any(feature = "http", feature = "https"))]
    fn uses_network(&self) -> bool {
        match self {
            Self::Html { base_url, .. } => crate::network::is_web_url(base_url),
            Self::Network(_) => true,
        }
    }
}

#[derive(Clone, Copy)]
enum HistoryAction {
    Push,
    Keep,
    Traverse(usize),
}

#[cfg(not(feature = "html"))]
#[derive(Clone, Copy)]
struct Block {
    text_start: usize,
    text_end: usize,
    heading: bool,
    preformatted: bool,
}

#[cfg(not(feature = "html"))]
struct Document {
    title: String,
    text: String,
    background: Option<[u8; 4]>,
    foreground: [u8; 4],
    blocks: Vec<Block>,
}

pub struct View {
    pub renderer: ULRenderer,
    pub session: ULSession,
    pub config: ViewConfig,
    width: u32,
    height: u32,
    surface: Box<BitmapSurface>,
    html: std::sync::Arc<str>,
    source: PageSource,
    url: String,
    title: String,
    #[cfg(feature = "html")]
    document: Option<crate::document::Document>,
    history: Vec<PageSource>,
    history_index: usize,
    loading: bool,
    settled: bool,
    visible: bool,
    focused: bool,
    input_focused: bool,
    needs_paint: bool,
    max_render_fps: u32,
    scroll_x: i32,
    scroll_y: i32,
    mouse_x: i32,
    mouse_y: i32,
    mouse_down: bool,
    render_target: ULRenderTarget,
    #[cfg(feature = "gpu_native")]
    gpu_driver_generation: u64,
    javascript_hook: Option<JavaScriptHook>,
    #[cfg(feature = "javascript")]
    js_context: crate::javascript::JSGlobalContextRef,
    #[cfg(all(feature = "html", feature = "javascript"))]
    browser: Option<crate::browser::Shared>,
    callback_depth: u32,
    destroy_pending: bool,
    destroying: bool,
    operation_depth: u32,
    navigation_generation: u64,
    borrowed_url: ULString,
    borrowed_title: ULString,
    borrowed_script_result: ULString,
    borrowed_exception: ULString,
    begin_loading: Callback,
    finish_loading: Callback,
    fail_loading: Callback,
    window_ready: Callback,
    dom_ready: Callback,
    change_title: Callback,
    change_url: Callback,
    change_tooltip: Callback,
    change_cursor: Callback,
    editable_state: Callback,
    update_composition: Callback,
    discard_composition: Callback,
    console: Callback,
    create_child: Callback,
    create_inspector: Callback,
    update_history: Callback,
    page_settled: Callback,
    request_close: Callback,
    download_next_id: Callback,
    download_request: Callback,
    download_begin: Callback,
    download_data: Callback,
    download_finish: Callback,
    download_fail: Callback,
    network_request: Callback,
    // Dropped after every callback slot: their destructors may reject a new
    // registration, but must never access an already-destroyed retirement list.
    retired_callbacks: Vec<Callback>,
}

impl View {
    /// Install a script evaluator without coupling this module to a JS crate.
    pub fn set_javascript_hook(&mut self, hook: Option<JavaScriptHook>) {
        self.javascript_hook = hook;
    }

    fn paint(this: ULView) {
        // Host callbacks (GPUDriver, logger and listeners) may re-enter Render.
        // Do not create a second mutable borrow while this View is active.
        if unsafe { this.as_ref() }
            .is_none_or(|view| view.operation_depth != 0 || view.destroy_pending || view.destroying)
        {
            return;
        }
        let Some(view) = (unsafe { this.as_mut() }) else {
            return;
        };
        view.operation_depth += 1;
        let renderer = view.renderer;
        if let Some(renderer) = unsafe { renderer.as_mut() } {
            renderer.operation_depth += 1;
        }
        Self::paint_inner(this);
        finish_view_operation(this);
        if let Some(renderer) = unsafe { renderer.as_mut() } {
            renderer.operation_depth = renderer.operation_depth.saturating_sub(1);
        }
        finish_renderer_operation(renderer);
    }

    fn paint_inner(this: ULView) {
        // Destruction is deferred by `paint`, so callback-driven destruction
        // cannot invalidate this reference before `paint_inner` returns.
        let this_ref = unsafe { &mut *this };
        if !this_ref.visible || !this_ref.needs_paint {
            return;
        }
        let generation = this_ref.navigation_generation;
        let view = this_ref;
        #[cfg(feature = "html")]
        let pixels = view.document.as_mut().and_then(|document| {
            document.render(view.width, view.height, view.scroll_x, view.scroll_y)
        });
        #[cfg(not(feature = "html"))]
        let pixels = {
            let mut document = parse_document(&view.html, view.config.background_color);
            document.background = document.background.or(Some(rgba_from_config(
                view.config.background_color,
                view.config.is_transparent,
            )));
            Some(rasterize(
                &document,
                view.width,
                view.height,
                view.config.font_size_default,
                view.scroll_x,
                view.scroll_y,
            ))
        };
        if let Some(pixels) = pixels {
            view.surface.replace_pixels(&pixels);
        } else {
            // A document that could not be created or rendered did not produce
            // a replacement frame. Keep the previous pixels and dirty state.
            return;
        }
        #[cfg(feature = "gpu_native")]
        if view.config.is_accelerated {
            // A GPUDriver callback may synchronously resize this View. Keep an
            // independent snapshot so no callback can invalidate upload bytes.
            // A native context-validation callback or legacy GPUDriver callback
            // may resize/destroy the View. Keep upload bytes independently live.
            let pixels = view.surface.copy_pixels();
            let row_bytes = view.surface.bitmap.row_bytes as usize;
            let target = crate::gpu_native::render_cpu_view(
                this,
                view.width,
                view.height,
                &pixels,
                row_bytes,
            );
            // End the previous borrow before invoking the host. Re-acquire it
            // afterwards: callbacks may resize, navigate or destroy this View.
            let succeeded = match target {
                Ok(target) => {
                    let view = unsafe { &mut *this };
                    view.gpu_driver_generation = crate::gpu_native::generation();
                    view.render_target = target;
                    true
                }
                Err(error) => {
                    let view = unsafe { &mut *this };
                    view.render_target.is_empty = true;
                    crate::platform::log(1, &error);
                    false
                }
            };
            // A nested navigation or resize must be painted by a later render.
            if !succeeded || unsafe { &*this }.navigation_generation != generation {
                return;
            }
        }
        if unsafe { &*this }.navigation_generation == generation {
            unsafe { &mut *this }.needs_paint = false;
        }
    }

    fn set_title(this: ULView, title: String) {
        let view = unsafe { &mut *this };
        if view.title == title {
            return;
        }
        view.title = title;
        let borrowed = owned_string(&view.title);
        invoke_callback(
            this,
            |view| &view.change_title,
            |call| {
                // SAFETY: The erased pointer has TextCallback's registered ABI.
                let callback: TextCallback = unsafe { std::mem::transmute(call.function) };
                // SAFETY: Registration guarantees the matching callback/user-data pair.
                unsafe { callback(call.user_data, this, borrowed) };
            },
        );
        // Callback arguments have an independent lifetime from getter strings.
        unsafe { crate::string::ulDestroyString(borrowed) };
    }

    fn set_url(this: ULView, url: String) {
        let view = unsafe { &mut *this };
        if view.url == url {
            return;
        }
        view.url = url;
        let borrowed = owned_string(&view.url);
        invoke_callback(
            this,
            |view| &view.change_url,
            |call| {
                // SAFETY: The erased pointer has TextCallback's registered ABI.
                let callback: TextCallback = unsafe { std::mem::transmute(call.function) };
                // SAFETY: Registration guarantees the matching callback/user-data pair.
                unsafe { callback(call.user_data, this, borrowed) };
            },
        );
        // SAFETY: This temporary callback argument is owned by us.
        unsafe { crate::string::ulDestroyString(borrowed) };
        #[cfg(all(feature = "html", feature = "javascript"))]
        sync_browser_url(this);
    }

    fn notify_load(this: ULView, load: fn(&View) -> &Callback, url: &str) {
        let url = borrowed_copy(url);
        invoke_callback(this, load, |call| {
            // SAFETY: The erased pointer has LoadCallback's registered ABI.
            let callback: LoadCallback = unsafe { std::mem::transmute(call.function) };
            // SAFETY: Registration guarantees the matching callback/user-data pair.
            unsafe { callback(call.user_data, this, MAIN_FRAME_ID, true, url) };
        });
        // SAFETY: This temporary callback argument is owned by us.
        unsafe { crate::string::ulDestroyString(url) };
    }

    #[cfg(any(feature = "http", feature = "https"))]
    fn fail_navigation(this: ULView, url: &str, error: crate::network::NetworkError) {
        // SAFETY: This navigation still owns the live View operation.
        unsafe { (*this).loading = false };
        let args = [owned_string(url), owned_string(&error.message), owned_string("neo-ultralight.network")];
        invoke_callback(this, |view| &view.fail_loading, |call| {
            // SAFETY: Registration guarantees the ABI and args live through the call.
            unsafe {
                let callback: FailLoadingCallback = std::mem::transmute(call.function);
                callback(call.user_data, this, MAIN_FRAME_ID, true, args[0], args[1], args[2], error.code);
            }
        });
        for arg in args {
            // SAFETY: Each string is owned by this invocation.
            unsafe { crate::string::ulDestroyString(arg) };
        }
    }

    fn load(this: ULView, source: PageSource, history: HistoryAction) {
        let view = unsafe { &mut *this };
        view.navigation_generation = view.navigation_generation.wrapping_add(1);
        let generation = view.navigation_generation;
        view.loading = true;
        view.settled = false;
        #[cfg(any(feature = "http", feature = "https"))]
        let uses_network = source.uses_network();
        #[cfg(not(any(feature = "http", feature = "https")))]
        let uses_network = false;
        let requested_url = source.url();
        // Keep legacy URL notifications for offline HTML; network navigations commit
        // their final URL only after the main response and document have succeeded.
        if !uses_network {
            View::set_url(this, requested_url.to_owned());
            if !navigation_current(this, generation) { return; }
        }
        View::notify_load(this, |view| &view.begin_loading, requested_url);
        if !navigation_current(this, generation) { return; }
        #[cfg(any(feature = "http", feature = "https"))]
        let mut network = uses_network.then(crate::network::PageNetwork::new);
        let (html, url) = match &source {
            PageSource::Html { html, base_url } => (html.clone(), base_url.clone()),
            #[cfg(any(feature = "http", feature = "https"))]
            PageSource::Network(url) => match network.as_mut().unwrap().document(url) {
                Ok(response) => (crate::network::text(&response.body).into(), response.final_url.into()),
                Err(error) => return View::fail_navigation(this, url, error),
            },
        };
        // SAFETY: Checked after the last external callback; the network client
        // and litehtml resource loader do not call host code.
        let view = unsafe { &mut *this };
        let javascript_enabled = view.config.enable_javascript;
        #[cfg(feature = "html")]
        #[cfg(any(feature = "http", feature = "https"))]
        let (document, scripts) = if let Some(network) = network {
            let Some((document, scripts)) = crate::document::Document::load_web(
                &html, &url, network, view.width, view.height, javascript_enabled,
            ) else {
                return View::fail_navigation(this, &url, crate::network::NetworkError::new("Could not parse HTML document"));
            };
            (Some(document), scripts)
        } else {
            (crate::document::Document::load(&html, &url), Vec::new())
        };
        #[cfg(all(feature = "html", not(any(feature = "http", feature = "https"))))]
        let document = crate::document::Document::load(&html, &url);
        #[cfg(all(feature = "html", not(feature = "javascript"), any(feature = "http", feature = "https")))]
        let _ = scripts;
        match history {
            HistoryAction::Push => {
                view.history.truncate(view.history_index + 1);
                view.history.push(source.clone());
                view.history_index = view.history.len() - 1;
            }
            HistoryAction::Traverse(index) => view.history_index = index,
            HistoryAction::Keep => {}
        }
        let reset_context = uses_network || {
            #[cfg(any(feature = "http", feature = "https"))]
            { view.source.uses_network() }
            #[cfg(not(any(feature = "http", feature = "https")))]
            { false }
        };
        #[cfg(all(feature = "html", feature = "javascript"))]
        if let Some(browser) = &view.browser {
            browser.borrow_mut().reset();
        }
        view.source = source;
        view.html = html;
        #[cfg(feature = "html")]
        { view.document = document; }
        view.scroll_x = 0;
        view.scroll_y = 0;
        view.input_focused = false;
        view.needs_paint = true;
        #[cfg(not(feature = "javascript"))]
        let _ = reset_context;
        #[cfg(feature = "javascript")]
        if reset_context {
            let old = std::mem::replace(&mut view.js_context, ptr::null_mut());
            #[cfg(feature = "html")]
            { view.browser = None; }
            // SAFETY: The View is releasing its owned reference. A running script
            // may hold an additional reference across a reentrant navigation.
            unsafe { crate::javascript::JSGlobalContextRelease(old) };
        }
        if !navigation_current(this, generation) { return; }
        if uses_network {
            View::set_url(this, url.clone());
            if !navigation_current(this, generation) { return; }
        }
        if javascript_enabled {
            View::notify_load(this, |view| &view.window_ready, &url);
        }
        #[cfg(all(feature = "html", feature = "javascript", any(feature = "http", feature = "https")))]
        if navigation_current(this, generation) && !scripts.is_empty() {
            // SAFETY: The current navigation guarantees a live View.
            let context = unsafe { ulViewGetJSContext(this) };
            crate::javascript::run_page_scripts(context, scripts, || navigation_current(this, generation));
        }
        if !navigation_current(this, generation) {
            return;
        }
        // SAFETY: Checked immediately after the external callback returned.
        let view = unsafe { &mut *this };
        #[cfg(feature = "html")]
        let title = view
            .document
            .as_ref()
            .map(|document| document.title.clone())
            .unwrap_or_default();
        #[cfg(not(feature = "html"))]
        let title = parse_document(&view.html, view.config.background_color).title;
        View::set_title(this, title);
        if !navigation_current(this, generation) {
            return;
        }
        if matches!(history, HistoryAction::Push | HistoryAction::Traverse(_)) {
            invoke_callback(
                this,
                |view| &view.update_history,
                |call| {
                    // SAFETY: The erased pointer has ViewCallback's registered ABI.
                    let callback: ViewCallback = unsafe { std::mem::transmute(call.function) };
                    // SAFETY: Registration guarantees this callback/user-data pair.
                    unsafe { callback(call.user_data, this) };
                },
            );
        }
        if !navigation_current(this, generation) {
            return;
        }
        View::notify_load(this, |view| &view.dom_ready, &url);
        if !navigation_current(this, generation) {
            return;
        }
        // SAFETY: Checked immediately after the external callback returned.
        let view = unsafe { &mut *this };
        #[cfg(all(feature = "html", feature = "javascript"))]
        if javascript_enabled {
            if let Some(browser) = browser_context(this) {
                let context = unsafe { (*this).js_context };
                crate::javascript::with_context(context, |global| {
                    let _ = global.context.with(|ctx| crate::browser::Browser::ready(&ctx));
                });
                apply_browser_actions(this);
            }
        }
        // SAFETY: browser callbacks may navigate or request destruction.
        if !navigation_current(this, generation) { return; }
        let view = unsafe { &mut *this };
        view.loading = false;
        View::notify_load(this, |view| &view.finish_loading, &url);
        if !navigation_current(this, generation) {
            return;
        }
        // SAFETY: Checked immediately after the external callback returned.
        let view = unsafe { &mut *this };
        view.settled = true;
        invoke_callback(
            this,
            |view| &view.page_settled,
            |call| {
                let url = borrowed_copy(&url);
                // SAFETY: The erased pointer has SettledCallback's registered ABI.
                let callback: SettledCallback = unsafe { std::mem::transmute(call.function) };
                // SAFETY: Registration guarantees this callback/user-data pair.
                unsafe { callback(call.user_data, this, url) };
                // SAFETY: This temporary callback argument is owned by us.
                unsafe { crate::string::ulDestroyString(url) };
            },
        );
    }

    fn navigate_history(this: ULView, offset: i32) {
        let view = unsafe { &mut *this };
        let Some(index) = view.history_index.checked_add_signed(offset as isize) else {
            return;
        };
        if offset == 0 || index >= view.history.len() {
            return;
        }
        let source = view.history[index].clone();
        View::load(this, source, HistoryAction::Traverse(index));
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.destroying = true;
        #[cfg(all(feature = "html", feature = "javascript"))]
        {
            let browser = self.browser.take();
            if let Some(browser) = &browser {
                browser.borrow_mut().reset();
            }
            drop(browser);
        }
        // Detach this handle before invoking a host GPUDriver. A destroy
        // callback may destroy the Renderer, which must not reclaim this View
        // again while its destructor is still running.
        if let Some(renderer) = unsafe { self.renderer.as_mut() } {
            renderer.views.retain(|entry| *entry != self as *mut View);
        }
        #[cfg(feature = "gpu_native")]
        crate::gpu_native::destroy_cpu_view(self);
        drop(std::mem::take(&mut self.retired_callbacks));
        #[cfg(feature = "javascript")]
        unsafe {
            crate::javascript::JSGlobalContextRelease(self.js_context)
        };
        // SAFETY: All callback slots own one registration. Drop them before
        // returning the View allocation to the allocator.
        unsafe {
            crate::string::ulDestroyString(self.borrowed_url);
            crate::string::ulDestroyString(self.borrowed_title);
            crate::string::ulDestroyString(self.borrowed_script_result);
            crate::string::ulDestroyString(self.borrowed_exception);
        }
    }
}

#[cfg(all(feature = "html", feature = "javascript"))]
fn browser_context(this: ULView) -> Option<crate::browser::Shared> {
    let view = unsafe { this.as_mut() }?;
    if !view.config.enable_javascript { return None; }
    if view.js_context.is_null() {
        view.js_context = crate::javascript::create_context().cast();
    }
    if view.browser.is_none() {
        view.browser = crate::browser::Browser::install(view.js_context, this);
        // A network navigation creates its Browser after View::set_url. The
        // bootstrap's default about:blank must not hide that committed URL.
        sync_browser_url(this);
    }
    let browser = view.browser.clone()?;
    let context = view.js_context;
    let width = view.width;
    let height = view.height;
    let scroll_x = view.scroll_x;
    let scroll_y = view.scroll_y;
    {
        let mut browser_ref = browser.borrow_mut();
        browser_ref.viewport(width, height, scroll_x, scroll_y);
        if let Some(document) = view.document.as_mut() {
            browser_ref.attach(document);
        }
    }
    crate::javascript::with_context(context, |global| {
        let _ = global.context.with(|ctx| browser.borrow_mut().attach_js(&ctx));
    });
    Some(browser)
}

#[cfg(all(feature = "html", feature = "javascript"))]
fn apply_browser_actions(this: ULView) {
    let Some(view) = (unsafe { this.as_ref() }) else { return; };
    if view.destroy_pending { return; }
    let generation = view.navigation_generation;
    let Some(browser) = view.browser.clone() else { return; };
    let actions = browser.borrow_mut().take_actions();
    if actions.dirty {
        if let Some(view) = unsafe { this.as_mut() } { view.needs_paint = true; }
    }
    if let Some(title) = actions.title {
        View::set_title(this, title);
    }
    if !navigation_current(this, generation) { return; }
    if let Some(url) = actions.url {
        View::set_url(this, url);
    }
    if !navigation_current(this, generation) { return; }
    if let Some(offset) = actions.history {
        if offset != 0 { View::navigate_history(this, offset); }
    } else if let Some(url) = actions.navigate {
        let url = owned_string(&url);
        unsafe { ulViewLoadURL(this, url) };
        unsafe { crate::string::ulDestroyString(url) };
    }
}

#[cfg(all(feature = "html", feature = "javascript"))]
pub(crate) fn browser_log(this: ULView, level: i32, message: &str) {
    let Some(view) = (unsafe { this.as_ref() }) else { return; };
    // Once deferred destruction is requested, no new host callbacks may run.
    // Keep a platform diagnostic for any remaining script in this JS turn.
    if view.destroy_pending || view.console.function.is_null() {
        crate::platform::log(level, message);
        return;
    }
    invoke_callback(this, |view| &view.console, |call| {
        let message = owned_string(message);
        let source = owned_string("");
        let callback: ConsoleCallback = unsafe { std::mem::transmute(call.function) };
        // SAFETY: registration guarantees the callback ABI. Both strings stay
        // live for the callback and are released after its borrowed use ends.
        unsafe {
            callback(call.user_data, this, 3, 0, message, 0, 0, source);
            crate::string::ulDestroyString(message);
            crate::string::ulDestroyString(source);
        }
    });
}

#[cfg(all(feature = "html", feature = "javascript"))]
fn sync_browser_url(this: ULView) {
    let Some(browser) = (unsafe { this.as_ref() }).and_then(|view| view.browser.clone()) else { return; };
    let url = unsafe { &*this }.url.clone();
    let context = unsafe { (*this).js_context };
    crate::javascript::with_context(context, |global| {
        let _ = global.context.with(|ctx| {
            ctx.globals().get::<_, rquickjs::Function>("__neo_set_url")?.call::<_, ()>((url,))
        });
    });
}

fn invoke_callback(
    this: ULView,
    select: impl FnOnce(&View) -> &Callback,
    invoke: impl FnOnce(CallbackCall),
) {
    // Copy the registration before calling C. No Rust reference crosses the
    // callback, which may mutate callbacks, navigate, or request destruction.
    let Some(view) = (unsafe { this.as_mut() }) else {
        return;
    };
    let Some(call) = select(view).call() else {
        return;
    };
    view.callback_depth += 1;
    invoke(call);
    // Destruction is deferred until the outer C API entry point returns.
    if let Some(view) = unsafe { this.as_mut() } {
        view.callback_depth = view.callback_depth.saturating_sub(1);
    }
}

fn navigation_current(this: ULView, generation: u64) -> bool {
    unsafe { this.as_ref() }
        .is_some_and(|view| !view.destroy_pending && view.navigation_generation == generation)
}

fn finish_renderer_operation(renderer: ULRenderer) {
    let Some(renderer_ref) = (unsafe { renderer.as_mut() }) else {
        return;
    };
    if !renderer_ref.destroy_pending || renderer_ref.destroying || renderer_ref.operation_depth != 0
    {
        return;
    }
    // Prevent callback/user-data destructors from recursively destroying this
    // renderer while its child list is being drained. Re-read the first entry
    // after every drop: external destructors may remove another quiescent View.
    renderer_ref.destroying = true;
    loop {
        let Some(view) =
            (unsafe { renderer.as_ref() }).and_then(|renderer| renderer.views.first().copied())
        else {
            break;
        };
        let quiescent = unsafe { view.as_ref() }.is_some_and(|view| {
            view.operation_depth == 0 && view.callback_depth == 0 && !view.destroying
        });
        if !quiescent {
            // The active View's outer finish_view_operation will resume this.
            unsafe { (*renderer).destroying = false };
            return;
        }
        // SAFETY: this View is inactive; Renderer::drop handles an empty list.
        unsafe { (*view).destroying = true };
        unsafe { drop(Box::from_raw(view)) };
    }
    // SAFETY: all children have been removed and no operation borrows this box.
    unsafe { drop(Box::from_raw(renderer)) };
}

/// Drop a View while pinning its Renderer across arbitrary user-data destructors.
fn drop_view_now(this: ULView) {
    if this.is_null() {
        return;
    }
    // Do not retain a Rust reference across external user-data destructors.
    let renderer = unsafe { (*this).renderer };
    if let Some(renderer) = unsafe { renderer.as_mut() } {
        renderer.operation_depth += 1;
    }
    unsafe { (*this).destroying = true };
    // SAFETY: the caller has established that this View is inactive and owned.
    unsafe { drop(Box::from_raw(this)) };
    if let Some(renderer) = unsafe { renderer.as_mut() } {
        renderer.operation_depth = renderer.operation_depth.saturating_sub(1);
    }
    finish_renderer_operation(renderer);
}

/// Release retired callbacks before returning borrowed script results.
/// Returns false when destruction was requested by a user-data destructor.
fn drain_retired_callbacks(this: ULView) -> bool {
    let can_drain = unsafe { this.as_ref() }.is_some_and(|view| {
        view.callback_depth == 0 && !view.destroying
    });
    if !can_drain {
        return true;
    }
    // Keep this View alive across arbitrary destructors, including ones that
    // reenter script evaluation or register more callbacks for retirement.
    unsafe { (*this).operation_depth += 1 };
    loop {
        let retired = std::mem::take(&mut unsafe { &mut *this }.retired_callbacks);
        if retired.is_empty() {
            break;
        }
        drop(retired);
    }
    let alive = unsafe { this.as_ref() }
        .is_some_and(|view| !view.destroy_pending && !view.destroying);
    if let Some(view) = unsafe { this.as_mut() } {
        view.operation_depth = view.operation_depth.saturating_sub(1);
    }
    // Do not destroy here: an evaluation caller still has its own epilogue.
    alive
}

fn finish_view_operation(this: ULView) {
    let Some(view) = (unsafe { this.as_mut() }) else {
        return;
    };
    view.operation_depth = view.operation_depth.saturating_sub(1);
    let has_retired = !view.retired_callbacks.is_empty();
    if has_retired {
        drain_retired_callbacks(this);
    }
    let can_destroy = unsafe { this.as_ref() }.is_some_and(|view| {
        view.destroy_pending
            && view.callback_depth == 0
            && view.operation_depth == 0
            && !view.destroying
    });
    if can_destroy {
        drop_view_now(this);
    }
}

fn borrowed_copy(value: &str) -> ULString {
    owned_string(value)
}

fn replace_borrowed(slot: &mut ULString, value: &str) -> ULString {
    let replacement = owned_string(value);
    let previous = std::mem::replace(slot, replacement);
    // SAFETY: `slot` exclusively owns the previous allocation, if any.
    unsafe { crate::string::ulDestroyString(previous) };
    replacement
}

fn valid_size(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= UL_BITMAP_MAX_DIMENSION && height <= UL_BITMAP_MAX_DIMENSION
}

#[unsafe(no_mangle)]
pub extern "C" fn ulCreateRenderer(config: ULConfig) -> ULRenderer {
    // SAFETY: Callers provide a live immutable config for the duration of this call.
    let config = unsafe { config.as_ref() }.cloned().unwrap_or_default();
    Box::into_raw(Box::new(Renderer::new(config)))
}

/// # Safety
/// `renderer` must be an owned renderer and must not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyRenderer(renderer: ULRenderer) {
    let Some(renderer_ref) = (unsafe { renderer.as_mut() }) else {
        return;
    };
    if renderer_ref.destroying {
        return;
    }
    renderer_ref.destroy_pending = true;
    for &view in &renderer_ref.views {
        unsafe { (*view).destroy_pending = true };
    }
    if renderer_ref.operation_depth == 0 {
        finish_renderer_operation(renderer);
    }
}

/// # Safety
/// `renderer` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulUpdate(renderer: ULRenderer) {
    let Some(renderer_ref) = (unsafe { renderer.as_mut() }) else {
        return;
    };
    renderer_ref.operation_depth += 1;
    let now = Instant::now();
    let mut ready = Vec::new();
    if let Ok(mut tasks) = unsafe { &*renderer }.tasks.lock() {
        let mut waiting = VecDeque::new();
        while let Some(task) = tasks.pop_front() {
            if task.not_before.is_none_or(|deadline| deadline <= now) {
                ready.push(task);
            } else {
                waiting.push_back(task);
            }
        }
        // Tasks posted by a task run during the following ulUpdate call.
        waiting.append(&mut tasks);
        *tasks = waiting;
    }
    for mut task in ready {
        // Destruction cancels the rest of this batch, but every transferred
        // user-data ownership is still released exactly once.
        if unsafe { renderer.as_ref() }.is_none_or(|renderer| renderer.destroy_pending) {
            if let Some(destroy) = task.destroy.take() {
                // SAFETY: the cancelled task still owns its user data.
                unsafe { destroy(task.user_data) };
            }
            continue;
        }
        if let Some(function) = task.function {
            // SAFETY: The task and user data were registered as a pair.
            unsafe { function(task.user_data) };
        }
        if let Some(destroy) = task.destroy.take() {
            // SAFETY: Exactly one owner was transferred with the posted task.
            unsafe { destroy(task.user_data) };
        }
    }
    #[cfg(all(feature = "html", feature = "javascript"))]
    {
        let views = renderer_ref.views.clone();
        for view in views {
            if unsafe { view.as_ref() }.is_none_or(|view| view.destroy_pending) { continue; }
            unsafe { (*view).operation_depth += 1 };
            let generation = unsafe { (*view).navigation_generation };
            if let Some(browser) = browser_context(view) {
                let context = unsafe { (*view).js_context };
                crate::javascript::with_context(context, |global| {
                    let _ = global.context.with(|ctx| crate::browser::Browser::run_timers(&ctx, &browser));
                });
                if navigation_current(view, generation) {
                    apply_browser_actions(view);
                }
            }
            finish_view_operation(view);
            if unsafe { renderer.as_ref() }.is_none_or(|renderer| renderer.destroy_pending) { break; }
        }
    }
    if let Some(renderer_ref) = unsafe { renderer.as_mut() } {
        renderer_ref.operation_depth = renderer_ref.operation_depth.saturating_sub(1);
    }
    finish_renderer_operation(renderer);
}

#[unsafe(no_mangle)]
pub extern "C" fn ulRefreshDisplay(_renderer: ULRenderer, _display_id: u32) {}

#[unsafe(no_mangle)]
pub extern "C" fn ulRefreshDisplayWithTimestamp(
    _renderer: ULRenderer,
    _display_id: u32,
    _target_timestamp: f64,
) {
}

/// # Safety
/// `renderer` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulRendererSetDisplayRefreshRate(
    renderer: ULRenderer,
    display_id: u32,
    refresh_rate: f64,
) {
    if let Some(renderer) = unsafe { renderer.as_mut() } {
        if refresh_rate.is_finite() && refresh_rate >= 0.0 {
            renderer.refresh_rates.insert(display_id, refresh_rate);
        }
    }
}

/// # Safety
/// `renderer` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulRendererGetDisplayRefreshRate(
    renderer: ULRenderer,
    display_id: u32,
) -> f64 {
    unsafe { renderer.as_ref() }
        .and_then(|renderer| renderer.refresh_rates.get(&display_id).copied())
        .unwrap_or(0.0)
}

/// # Safety
/// `renderer` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulRendererSetDisplayUsesCustomClock(
    renderer: ULRenderer,
    display_id: u32,
    uses_custom_clock: bool,
) {
    if let Some(renderer) = unsafe { renderer.as_mut() } {
        renderer.custom_clocks.insert(display_id, uses_custom_clock);
    }
}

/// # Safety
/// `renderer` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulRendererGetDisplayUsesCustomClock(
    renderer: ULRenderer,
    display_id: u32,
) -> bool {
    unsafe { renderer.as_ref() }
        .and_then(|renderer| renderer.custom_clocks.get(&display_id).copied())
        .unwrap_or(false)
}

/// # Safety
/// `renderer` and all registered views must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulRender(renderer: ULRenderer) {
    crate::ffi(|| {
        if let Some(renderer_ref) = unsafe { renderer.as_mut() } {
            renderer_ref.operation_depth += 1;
            Renderer::render(renderer, None);
            if let Some(renderer_ref) = unsafe { renderer.as_mut() } {
                renderer_ref.operation_depth = renderer_ref.operation_depth.saturating_sub(1);
            }
            finish_renderer_operation(renderer);
        }
    });
}

fn post_task(
    renderer: ULRenderer,
    delay_ms: Option<f64>,
    task: Option<unsafe extern "C" fn(*mut c_void)>,
    user_data: *mut c_void,
    destroy: ULUserDataDestroyCallback,
) {
    if renderer.is_null() || task.is_none() {
        if let Some(destroy) = destroy {
            // SAFETY: Rejected tasks release their transferred user data now.
            unsafe { destroy(user_data) };
        }
        return;
    }
    let delay = delay_ms
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
        .max(0.0);
    let task = PostedTask {
        function: task,
        user_data,
        destroy,
        not_before: delay_ms
            .map(|_| Instant::now() + std::time::Duration::from_secs_f64(delay / 1000.0)),
    };
    // SAFETY: Null was handled above; caller supplies a live renderer.
    if let Some(renderer) = unsafe { renderer.as_ref() } {
        if let Ok(mut tasks) = renderer.tasks.lock() {
            tasks.push_back(task);
            return;
        }
    }
    if let Some(destroy) = task.destroy {
        // SAFETY: A task that could not be queued must still release its data.
        unsafe { destroy(task.user_data) };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ulRendererPostTask(
    renderer: ULRenderer,
    task: Option<unsafe extern "C" fn(*mut c_void)>,
    user_data: *mut c_void,
    destroy: ULUserDataDestroyCallback,
) {
    post_task(renderer, None, task, user_data, destroy);
}

#[unsafe(no_mangle)]
pub extern "C" fn ulRendererPostDelayedTask(
    renderer: ULRenderer,
    delay_ms: f64,
    task: Option<unsafe extern "C" fn(*mut c_void)>,
    user_data: *mut c_void,
    destroy: ULUserDataDestroyCallback,
) {
    post_task(renderer, Some(delay_ms), task, user_data, destroy);
}

#[unsafe(no_mangle)]
pub extern "C" fn ulRecycle(_renderer: ULRenderer, _mode: i32) {}
#[unsafe(no_mangle)]
pub extern "C" fn ulPurgeMemory(_renderer: ULRenderer) {}
#[unsafe(no_mangle)]
pub extern "C" fn ulLogMemoryUsage(_renderer: ULRenderer) {}

/// # Safety
/// `address` must be null or a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulStartRemoteInspectorServer(
    _renderer: ULRenderer,
    _address: *const c_char,
    _port: u16,
) -> bool {
    false
}

/// # Safety
/// `view_array` must be null when empty, or valid for `view_array_len` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulRenderOnly(
    renderer: ULRenderer,
    view_array: *mut ULView,
    view_array_len: u32,
) {
    crate::ffi(|| {
        if view_array_len > 0 && view_array.is_null() {
            return;
        }
        // SAFETY: The caller supplied an array with this many readable handles.
        let views = if view_array_len == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(view_array, view_array_len as usize) }
        };
        if let Some(renderer_ref) = unsafe { renderer.as_mut() } {
            renderer_ref.operation_depth += 1;
            Renderer::render(renderer, Some(views));
            if let Some(renderer_ref) = unsafe { renderer.as_mut() } {
                renderer_ref.operation_depth = renderer_ref.operation_depth.saturating_sub(1);
            }
            finish_renderer_operation(renderer);
        }
    });
}

/// # Safety
/// `renderer` must be live. The returned string is owned by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulGetMemoryUsage(renderer: ULRenderer) -> ULString {
    let views = unsafe { renderer.as_ref() }.map_or(0, |renderer| renderer.views.len());
    owned_string(format!(
        "Neo Ultralight: {views} view(s); temporary HTML raster backend"
    ))
}

/// # Safety
/// `renderer` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulRendererSetSystemColorScheme(renderer: ULRenderer, scheme: i32) {
    if let Some(renderer) = unsafe { renderer.as_mut() } {
        if matches!(scheme, COLOR_SCHEME_LIGHT | COLOR_SCHEME_DARK) {
            renderer.system_color_scheme = scheme;
            for &view in &renderer.views {
                if let Some(view) = unsafe { view.as_mut() } {
                    if view.config.preferred_color_scheme == COLOR_SCHEME_AUTO {
                        view.needs_paint = true;
                    }
                }
            }
        }
    }
}

/// # Safety
/// `renderer` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulRendererGetSystemColorScheme(renderer: ULRenderer) -> i32 {
    unsafe { renderer.as_ref() }.map_or(COLOR_SCHEME_LIGHT, |renderer| renderer.system_color_scheme)
}

/// # Safety
/// `renderer` and `name` must be live. The returned Session is owned by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulCreateSession(
    renderer: ULRenderer,
    is_persistent: bool,
    name: ULString,
) -> ULSession {
    let cache_path =
        unsafe { renderer.as_ref() }.map_or_else(String::new, |r| r.config.cache_path.clone());
    Box::into_raw(Box::new(Session::new(
        string(name),
        is_persistent,
        cache_path,
        true,
    )))
}

/// # Safety
/// `session` must be an owned session and must not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroySession(session: ULSession) {
    if !session.is_null() && unsafe { (*session).owned } {
        // SAFETY: Only owned session handles originate from Box::into_raw here.
        drop(unsafe { Box::from_raw(session) });
    }
}

/// # Safety
/// `renderer` must be live. The returned default session is borrowed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDefaultSession(renderer: ULRenderer) -> ULSession {
    unsafe { renderer.as_mut() }.map_or(ptr::null_mut(), |renderer| &mut *renderer.default_session)
}

macro_rules! session_getters {
    ($($name:ident -> $ty:ty => $value:expr),* $(,)?) => {$ (
        /// # Safety
        /// `session` must be live.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(session: ULSession) -> $ty {
            unsafe { session.as_ref() }.map_or_default($value)
        }
    )* };
}
session_getters! {
    ulSessionIsPersistent -> bool => |session: &Session| session.is_persistent,
    ulSessionGetId -> u64 => |session: &Session| session.id,
}

/// # Safety
/// `session` must be live. The returned string is borrowed until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSessionGetName(session: ULSession) -> ULString {
    let Some(session) = (unsafe { session.as_mut() }) else {
        return ptr::null_mut();
    };
    replace_borrowed(&mut session.borrowed_name, &session.name)
}

/// # Safety
/// `session` must be live. The returned string is borrowed until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulSessionGetDiskPath(session: ULSession) -> ULString {
    let Some(session) = (unsafe { session.as_mut() }) else {
        return ptr::null_mut();
    };
    replace_borrowed(&mut session.borrowed_path, &session.disk_path)
}

/// # Safety
/// Live handles must be supplied. `view_config` is only read; `session` is borrowed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulCreateView(
    renderer: ULRenderer,
    width: u32,
    height: u32,
    view_config: ULViewConfig,
    session: ULSession,
) -> ULView {
    if renderer.is_null() || !valid_size(width, height) {
        return ptr::null_mut();
    }
    let config = unsafe { view_config.as_ref() }.cloned().unwrap_or_default();
    let Some(surface) = BitmapSurface::new(width, height, 1) else {
        return ptr::null_mut();
    };
    let session = if session.is_null() {
        unsafe { ulDefaultSession(renderer) }
    } else {
        session
    };
    if session.is_null() {
        return ptr::null_mut();
    }
    let focused = config.initial_focus;
    let max_render_fps = config.max_render_fps;
    let view = Box::new(View {
        renderer,
        session,
        width,
        height,
        render_target: ULRenderTarget {
            is_empty: true,
            width,
            height,
            texture_id: 0,
            texture_width: width,
            texture_height: height,
            texture_format: ULBitmapFormat::Bgra8UnormSrgb as u32,
            uv_coords: ULRect {
                left: 0.0,
                top: 0.0,
                right: 1.0,
                bottom: 1.0,
            },
            render_buffer_id: 0,
            ..Default::default()
        },
        #[cfg(feature = "gpu_native")]
        gpu_driver_generation: crate::gpu_native::generation(),
        config,
        surface: Box::new(surface),
        html: "".into(),
        source: PageSource::html(String::new(), String::new()),
        url: String::new(),
        title: String::new(),
        #[cfg(feature = "html")]
        document: None,
        history: Vec::new(),
        history_index: 0,
        loading: false,
        settled: false,
        visible: true,
        focused,
        input_focused: false,
        needs_paint: true,
        max_render_fps,
        scroll_x: 0,
        scroll_y: 0,
        mouse_x: 0,
        mouse_y: 0,
        mouse_down: false,
        javascript_hook: None,
        #[cfg(feature = "javascript")]
        js_context: ptr::null_mut(),
        #[cfg(feature = "html")]
        browser: None,
        callback_depth: 0,
        destroy_pending: false,
        destroying: false,
        operation_depth: 0,
        navigation_generation: 0,
        borrowed_url: ptr::null_mut(),
        borrowed_title: ptr::null_mut(),
        borrowed_script_result: ptr::null_mut(),
        borrowed_exception: ptr::null_mut(),
        begin_loading: Callback::empty(),
        finish_loading: Callback::empty(),
        fail_loading: Callback::empty(),
        window_ready: Callback::empty(),
        dom_ready: Callback::empty(),
        change_title: Callback::empty(),
        change_url: Callback::empty(),
        change_tooltip: Callback::empty(),
        change_cursor: Callback::empty(),
        editable_state: Callback::empty(),
        update_composition: Callback::empty(),
        discard_composition: Callback::empty(),
        console: Callback::empty(),
        create_child: Callback::empty(),
        create_inspector: Callback::empty(),
        update_history: Callback::empty(),
        page_settled: Callback::empty(),
        request_close: Callback::empty(),
        download_next_id: Callback::empty(),
        download_request: Callback::empty(),
        download_begin: Callback::empty(),
        download_data: Callback::empty(),
        download_finish: Callback::empty(),
        download_fail: Callback::empty(),
        network_request: Callback::empty(),
        retired_callbacks: Vec::new(),
    });
    let view = Box::into_raw(view);
    unsafe { (*view).surface.owner = view };
    // Destructors may attempt to create a child while their Renderer is closing.
    if unsafe { renderer.as_ref() }
        .is_some_and(|renderer| renderer.destroying || renderer.destroy_pending)
    {
        unsafe { drop(Box::from_raw(view)) };
        return ptr::null_mut();
    }
    // SAFETY: Null was rejected and the renderer remains alive for View lifetime.
    if let Some(renderer) = unsafe { renderer.as_mut() } {
        renderer.views.push(view);
        view
    } else {
        // SAFETY: The just-created handle has not escaped on this error path.
        unsafe { drop(Box::from_raw(view)) };
        ptr::null_mut()
    }
}

/// # Safety
/// `view` must be owned and must not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyView(view: ULView) {
    if let Some(view_ref) = unsafe { view.as_mut() } {
        if view_ref.destroying {
            return;
        }
        view_ref.destroy_pending = true;
        if view_ref.callback_depth == 0 && view_ref.operation_depth == 0 {
            // SAFETY: Guaranteed by this function's ownership contract.
            drop_view_now(view);
        }
    }
}

macro_rules! view_getters {
    ($($name:ident -> $ty:ty => $value:expr),* $(,)?) => {$ (
        /// # Safety
        /// `view` must be live.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(view: ULView) -> $ty {
            unsafe { view.as_ref() }.map_or_default($value)
        }
    )* };
}
view_getters! {
    ulViewGetWidth -> u32 => |view: &View| view.width,
    ulViewGetHeight -> u32 => |view: &View| view.height,
    ulViewGetDisplayId -> u32 => |view: &View| view.config.display_id,
    ulViewGetDeviceScale -> f64 => |view: &View| view.config.initial_device_scale,
    ulViewIsAccelerated -> bool => |view: &View| {
        #[cfg(feature = "gpu_native")]
        {
            view.config.is_accelerated && crate::gpu_native::accelerated_available()
        }
        #[cfg(not(feature = "gpu_native"))]
        {
            let _ = view;
            false
        }
    },
    ulViewIsTransparent -> bool => |view: &View| view.config.is_transparent,
    ulViewIsLoading -> bool => |view: &View| view.loading,
    ulViewIsSettled -> bool => |view: &View| view.settled,
    ulViewHasFocus -> bool => |view: &View| view.focused,
    ulViewHasInputFocus -> bool => |view: &View| view.focused && view.input_focused,
    ulViewIsVisible -> bool => |view: &View| view.visible,
    ulViewGetMaxRenderFps -> u32 => |view: &View| view.max_render_fps,
    ulViewGetPreferredColorScheme -> i32 => |view: &View| view.config.preferred_color_scheme,
    ulViewGetCompositorDebugInfoEnabled -> bool => |view: &View| view.config.enable_compositor_debug_info,
}

/// # Safety
/// `view` must be live. The returned string is borrowed until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewGetURL(view: ULView) -> ULString {
    let Some(view) = (unsafe { view.as_mut() }) else {
        return ptr::null_mut();
    };
    replace_borrowed(&mut view.borrowed_url, &view.url)
}

/// # Safety
/// `view` must be live. The returned string is borrowed until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewGetTitle(view: ULView) -> ULString {
    let Some(view) = (unsafe { view.as_mut() }) else {
        return ptr::null_mut();
    };
    replace_borrowed(&mut view.borrowed_title, &view.title)
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewSetDisplayId(view: ULView, display_id: u32) {
    if let Some(view) = unsafe { view.as_mut() } {
        view.config.display_id = display_id;
    }
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewSetDeviceScale(view: ULView, scale: f64) {
    if let Some(view) = unsafe { view.as_mut() } {
        if scale.is_finite() && scale > 0.0 {
            view.config.initial_device_scale = scale;
            view.needs_paint = true;
        }
    }
}

/// # Safety
/// `view` must be live. An accelerated View without a live driver returns an empty target.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewGetRenderTarget(view: ULView) -> ULRenderTarget {
    unsafe { view.as_ref() }.map_or_default(|view| {
        let accelerated = {
            #[cfg(feature = "gpu_native")]
            {
                view.config.is_accelerated && crate::gpu_native::accelerated_available()
            }
            #[cfg(not(feature = "gpu_native"))]
            {
                false
            }
        };
        #[cfg(feature = "gpu_native")]
        let accelerated =
            accelerated && view.gpu_driver_generation == crate::gpu_native::generation();
        if accelerated {
            view.render_target
        } else {
            ULRenderTarget {
                is_empty: true,
                ..Default::default()
            }
        }
    })
}

/// # Safety
/// `view` must be live. The returned surface is borrowed from the View.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewGetSurface(view: ULView) -> ULSurface {
    unsafe { view.as_mut() }.map_or(ptr::null_mut(), |view| {
        if unsafe { ulViewIsAccelerated(view) } {
            ptr::null_mut()
        } else {
            &mut *view.surface
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn ulViewLoadHTML(view: ULView, html_string: ULString) {
    // SAFETY: The C API delegates all validation to this call.
    unsafe { ulViewLoadHTMLWithParams(view, html_string, ptr::null_mut(), true) }
}

/// # Safety
/// All handles must be live. String arguments are copied.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewLoadHTMLWithParams(
    view: ULView,
    html_string: ULString,
    url: ULString,
    add_to_history: bool,
) {
    crate::ffi(|| {
        let (html, url) = (string(html_string), string(url));
        if let Some(view_ref) = unsafe { view.as_mut() } {
            view_ref.operation_depth += 1;
            let history = if add_to_history { HistoryAction::Push } else { HistoryAction::Keep };
            View::load(view, PageSource::html(html, url), history);
            finish_view_operation(view);
        }
    });
}

/// # Safety
/// `view` and `url_string` must be live. The URL is copied.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewLoadURL(view: ULView, url_string: ULString) {
    crate::ffi(|| {
        let url = string(url_string);
        if let Some(view_ref) = unsafe { view.as_mut() } {
            view_ref.operation_depth += 1;
            #[cfg(any(feature = "http", feature = "https"))]
            let source = PageSource::Network(url);
            #[cfg(not(any(feature = "http", feature = "https")))]
            let source = {
                let escaped = escape_html(&url);
                let html = format!(
                    "<html><head><title>{escaped}</title></head><body><h1>{escaped}</h1><p>URL loading is not available in this lightweight HTML backend.</p></body></html>"
                );
                PageSource::html(html, url)
            };
            View::load(view, source, HistoryAction::Push);
            finish_view_operation(view);
        }
    });
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewResize(view: ULView, width: u32, height: u32) {
    if let Some(view) = unsafe { view.as_mut() } {
        let scale = view.config.initial_device_scale;
        view.operation_depth += 1;
        resize_view(view, width, height, scale);
        finish_view_operation(view);
    }
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewResizeWithScale(
    view: ULView,
    width: u32,
    height: u32,
    device_scale: f64,
) {
    if let Some(view) = unsafe { view.as_mut() } {
        if device_scale.is_finite() && device_scale > 0.0 {
            view.operation_depth += 1;
            resize_view(view, width, height, device_scale);
            finish_view_operation(view);
        }
    }
}

fn resize_view(view: &mut View, width: u32, height: u32, scale: f64) {
    if !valid_size(width, height) {
        return;
    }
    // BitmapSurface::resize is atomic if allocation fails: keep old dimensions
    // unchanged in that case.
    let mut replacement = match BitmapSurface::new(width, height, 1) {
        Some(surface) => surface,
        None => return,
    };
    replacement.owner = view;
    std::mem::swap(&mut *view.surface, &mut replacement);
    view.width = width;
    view.height = height;
    view.config.initial_device_scale = scale;
    #[cfg(feature = "gpu_native")]
    crate::gpu_native::destroy_cpu_view(view);
    view.render_target = ULRenderTarget {
        is_empty: true,
        width,
        height,
        texture_width: width,
        texture_height: height,
        ..Default::default()
    };
    view.needs_paint = true;
}

/// # Safety
/// `view` must be live. The JavaScript backend is optional.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewLockJSContext(_view: ULView) -> *mut c_void {
    ptr::null_mut()
}
#[unsafe(no_mangle)]
pub extern "C" fn ulViewUnlockJSContext(_view: ULView) {}

/// # Safety
/// `view` and script strings must be live. Returned strings are borrowed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewEvaluateScript(
    view: ULView,
    js_string: ULString,
    exception: *mut ULString,
) -> ULString {
    unsafe { ulViewEvaluateScriptWithFrame(view, js_string, exception, ptr::null_mut()) }
}

/// # Safety
/// `view` and frame strings must be live. JavaScript context locking is unavailable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewLockJSContextWithFrame(
    _view: ULView,
    _frame: ULString,
) -> *mut c_void {
    ptr::null_mut()
}
#[unsafe(no_mangle)]
pub extern "C" fn ulViewUnlockJSContextWithFrame(_view: ULView, _frame: ULString) {}

/// # Safety
/// `view` must be live. The returned context is owned by the View.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewGetJSContext(view: ULView) -> ULJSContext {
    let Some(view) = (unsafe { view.as_mut() }) else {
        return ptr::null_mut();
    };
    if !view.config.enable_javascript {
        return ptr::null_mut();
    }
    #[cfg(feature = "javascript")]
    {
        #[cfg(feature = "html")]
        {
            return browser_context(view).map_or(ptr::null_mut(), |_| view.js_context.cast());
        }
        #[cfg(not(feature = "html"))]
        {
            if view.js_context.is_null() {
                view.js_context = crate::javascript::create_context().cast();
            }
            view.js_context.cast()
        }
    }
    #[cfg(not(feature = "javascript"))]
    {
        let _ = view;
        ptr::null_mut()
    }
}

/// # Safety
/// `view` and frame strings must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewJavaScriptVMWithFrame(
    _view: ULView,
    _frame: ULString,
) -> *mut c_void {
    ptr::null_mut()
}

/// # Safety
/// All supplied handles and the optional exception out-pointer must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewEvaluateScriptWithFrame(
    view: ULView,
    js_string: ULString,
    exception: *mut ULString,
    frame: ULString,
) -> ULString {
    let _ = frame;
    let script = string(js_string);
    let Some(view_ref) = (unsafe { view.as_mut() }) else {
        if !exception.is_null() {
            // SAFETY: Caller provided a writable out-pointer.
            unsafe { *exception = owned_string("") };
        }
        return ptr::null_mut();
    };
    view_ref.operation_depth += 1;
    #[cfg(all(feature = "html", feature = "javascript"))]
    let _ = browser_context(view);
    #[cfg(all(not(feature = "html"), feature = "javascript"))]
    if view_ref.js_context.is_null() {
        view_ref.js_context = crate::javascript::create_context().cast();
    }
    #[cfg(feature = "javascript")]
    let js_context = view_ref.js_context;
    let result = if let Some(hook) = view_ref.javascript_hook {
        hook(view_ref, &script)
    } else {
        #[cfg(feature = "javascript")]
        {
            crate::javascript::eval_string(js_context.cast(), &script)
        }
        #[cfg(not(feature = "javascript"))]
        {
            Ok(String::new())
        }
    };
    if unsafe { view.as_ref() }.is_none_or(|view| view.destroy_pending) {
        if !exception.is_null() {
            unsafe { *exception = ptr::null_mut() };
        }
        finish_view_operation(view);
        return ptr::null_mut();
    }
    #[cfg(all(feature = "html", feature = "javascript"))]
    apply_browser_actions(view);
    if unsafe { view.as_ref() }.is_none_or(|view| view.destroy_pending) {
        if !exception.is_null() {
            unsafe { *exception = ptr::null_mut() };
        }
        finish_view_operation(view);
        return ptr::null_mut();
    }
    // User-data destructors may reenter evaluation or destroy this View. Drain
    // them before publishing borrowed results, so the final operation epilogue
    // cannot invoke host code or invalidate the returned strings.
    if !drain_retired_callbacks(view) {
        if !exception.is_null() {
            unsafe { *exception = ptr::null_mut() };
        }
        finish_view_operation(view);
        return ptr::null_mut();
    }
    let (result, error) = match result {
        Ok(result) => (result, String::new()),
        Err(error) => (String::new(), error),
    };
    // Store borrowed results only after DOM actions and host callbacks finish:
    // those callbacks may reenter evaluation or request View destruction.
    let view_ref = unsafe { &mut *view };
    let result = replace_borrowed(&mut view_ref.borrowed_script_result, &result);
    replace_borrowed(&mut view_ref.borrowed_exception, &error);
    if !exception.is_null() {
        // SAFETY: Caller provided a writable out-pointer. The string remains
        // owned by the View as required by the C API.
        unsafe { *exception = view_ref.borrowed_exception };
    }
    finish_view_operation(view);
    result
}

/// # Safety
/// `view` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewCanGoBack(view: ULView) -> bool {
    unsafe { view.as_ref() }.is_some_and(|view| !view.history.is_empty() && view.history_index > 0)
}

/// # Safety
/// `view` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewCanGoForward(view: ULView) -> bool {
    unsafe { view.as_ref() }.is_some_and(|view| {
        view.history_index
            .checked_add(1)
            .is_some_and(|i| i < view.history.len())
    })
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewGoBack(view: ULView) {
    unsafe { ulViewGoToHistoryOffset(view, -1) }
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewGoForward(view: ULView) {
    unsafe { ulViewGoToHistoryOffset(view, 1) }
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewGoToHistoryOffset(view: ULView, offset: i32) {
    if let Some(view_ref) = unsafe { view.as_mut() } {
        view_ref.operation_depth += 1;
        View::navigate_history(view, offset);
        finish_view_operation(view);
    }
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewReload(view: ULView) {
    let Some(view_ref) = (unsafe { view.as_mut() }) else {
        return;
    };
    view_ref.operation_depth += 1;
    let source = view_ref.source.clone();
    View::load(view, source, HistoryAction::Keep);
    finish_view_operation(view);
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewStop(view: ULView) {
    if let Some(view) = unsafe { view.as_mut() } {
        view.loading = false;
        view.navigation_generation = view.navigation_generation.wrapping_add(1);
    }
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewFocus(view: ULView) {
    if let Some(view) = unsafe { view.as_mut() } {
        view.focused = true;
        view.needs_paint = true;
    }
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewUnfocus(view: ULView) {
    if let Some(view) = unsafe { view.as_mut() } {
        view.focused = false;
        view.needs_paint = true;
    }
}

/// # Safety
/// `view` and `key_event` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewFireKeyEvent(view: ULView, key_event: ULKeyEvent) {
    if let (Some(view_ref), Some(event)) = (unsafe { view.as_mut() }, unsafe { key_event.as_ref() }) {
        view_ref.operation_depth += 1;
        let generation = view_ref.navigation_generation;
        handle_key(view_ref, event);
        if navigation_current(view, generation) {
            #[cfg(all(feature = "html", feature = "javascript"))]
            apply_browser_actions(view);
        }
        finish_view_operation(view);
    }
}

fn handle_key(view: &mut View, event: &KeyEvent) {
    view.needs_paint = true;
    #[cfg(all(feature = "html", feature = "javascript"))]
    {
        let this = view as *mut View;
        let Some(browser) = browser_context(this) else { return; };
        let context = unsafe { (*this).js_context };
        let target = browser.borrow().focused();
        let name = match event.event_type { 1 => "keyup", 2 => "keypress", _ => "keydown" };
        let key = if !event.text.is_empty() { event.text.clone() } else { key_name(event.virtual_key_code).to_owned() };
        crate::javascript::with_context(context, |global| {
            let _ = global.context.with(|ctx| {
                let properties = rquickjs::Object::new(ctx.clone())?;
                properties.set("key", key)?;
                properties.set("code", key_name(event.virtual_key_code))?;
                properties.set("keyCode", event.virtual_key_code)?;
                properties.set("repeat", event.is_auto_repeat)?;
                crate::browser::Browser::event(&ctx, &browser, target, name, properties)
            });
        });
    }
    #[cfg(not(all(feature = "html", feature = "javascript")))]
    let _ = event;
}

#[cfg(all(feature = "html", feature = "javascript"))]
fn key_name(code: i32) -> &'static str {
    match code { 8 => "Backspace", 9 => "Tab", 13 => "Enter", 27 => "Escape", 32 => " ", 37 => "ArrowLeft", 38 => "ArrowUp", 39 => "ArrowRight", 40 => "ArrowDown", 46 => "Delete", _ => "Unidentified" }
}

/// # Safety
/// `view` and `mouse_event` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewFireMouseEvent(view: ULView, mouse_event: ULMouseEvent) {
    if let (Some(view_ref), Some(event)) = (unsafe { view.as_mut() }, unsafe { mouse_event.as_ref() }) {
        view_ref.operation_depth += 1;
        let generation = view_ref.navigation_generation;
        let event_type = event.event_type;
        let x = event.x;
        let y = event.y;
        let button = event.button;
        view_ref.mouse_x = x;
        view_ref.mouse_y = y;
        match event_type {
            1 => view_ref.mouse_down = true,
            2 => view_ref.mouse_down = false,
            _ => {}
        }
        view_ref.needs_paint = true;
        #[cfg(all(feature = "html", feature = "javascript"))]
        {
            let down = event_type == 1;
            if let Some(browser) = browser_context(view) {
                let context = view_ref.js_context;
                crate::javascript::with_context(context, |global| {
                    let _ = global.context.with(|ctx| {
                        let target = browser.borrow_mut().hit_test(&ctx, x, y)?;
                        let properties = rquickjs::Object::new(ctx.clone())?;
                        properties.set("clientX", x)?;
                        properties.set("clientY", y)?;
                        properties.set("button", button)?;
                        properties.set("buttons", i32::from(down))?;
                        let name = match event_type { 1 => "mousedown", 2 => "mouseup", _ => "mousemove" };
                        crate::browser::Browser::event(&ctx, &browser, target, name, properties.clone())?;
                        if down && navigation_current(view, generation) {
                            ctx.globals().get::<_, rquickjs::Function>("__neo_focus_target")?.call::<_, ()>((target,))?;
                        }
                        if event_type == 2 && navigation_current(view, generation) {
                            crate::browser::Browser::event(&ctx, &browser, target, "click", properties)?;
                        }
                        Ok::<(), rquickjs::Error>(())
                    });
                });
            }
            if navigation_current(view, generation) {
                apply_browser_actions(view);
            }
        }
        finish_view_operation(view);
    }
}

/// # Safety
/// `view` and `scroll_event` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewFireScrollEvent(view: ULView, scroll_event: ULScrollEvent) {
    if let (Some(view), Some(event)) = (unsafe { view.as_mut() }, unsafe { scroll_event.as_ref() })
    {
        let multiplier = if event.event_type == 1 {
            view.height.max(1) as i32
        } else {
            1
        };
        view.scroll_x = view
            .scroll_x
            .saturating_add(event.delta_x.saturating_mul(multiplier))
            .max(0);
        view.scroll_y = view
            .scroll_y
            .saturating_add(event.delta_y.saturating_mul(multiplier))
            .max(0);
        view.needs_paint = true;
    }
}

fn set_callback(
    view: ULView,
    select: impl FnOnce(&mut View) -> &mut Callback,
    function: *const c_void,
    user_data: *mut c_void,
    destroy: ULUserDataDestroyCallback,
) {
    // SAFETY: The public setter's contract requires a live mutable View or null.
    if unsafe { view.as_ref() }.is_some_and(|view| view.destroying) {
        if let Some(destroy) = destroy {
            // SAFETY: A rejected registration releases transferred user data.
            unsafe { destroy(user_data) };
        }
        return;
    }
    if let Some(view) = unsafe { view.as_mut() } {
        let previous = select(view).set(function, user_data, destroy);
        if view.callback_depth != 0 || view.operation_depth != 0 || view.destroying {
            view.retired_callbacks.extend(previous);
        }
    } else if let Some(destroy) = destroy {
        // SAFETY: A rejected registration releases transferred user data now.
        unsafe { destroy(user_data) };
    }
}

macro_rules! callback_setter {
    ($name:ident, $ty:ty, $field:ident) => {
        /// # Safety
        /// `view` must be live; callback and user data must remain a valid pair.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            view: ULView,
            callback: Option<$ty>,
            user_data: *mut c_void,
            destroy_user_data: ULUserDataDestroyCallback,
        ) {
            let function = callback.map_or(ptr::null(), |callback| callback as *const c_void);
            set_callback(
                view,
                |view| &mut view.$field,
                function,
                user_data,
                destroy_user_data,
            );
        }
    };
}

callback_setter!(ulViewSetChangeTitleCallback, TextCallback, change_title);
callback_setter!(ulViewSetChangeURLCallback, TextCallback, change_url);
callback_setter!(ulViewSetChangeTooltipCallback, TextCallback, change_tooltip);
callback_setter!(ulViewSetChangeCursorCallback, CursorCallback, change_cursor);
callback_setter!(
    ulViewSetChangeEditableStateCallback,
    EditableCallback,
    editable_state
);
callback_setter!(
    ulViewSetUpdateCompositionCallback,
    ViewCallback,
    update_composition
);
callback_setter!(
    ulViewSetDiscardCompositionCallback,
    ViewCallback,
    discard_composition
);
callback_setter!(ulViewSetAddConsoleMessageCallback, ConsoleCallback, console);
callback_setter!(
    ulViewSetCreateChildViewCallback,
    ChildViewCallback,
    create_child
);
callback_setter!(
    ulViewSetCreateInspectorViewCallback,
    InspectorViewCallback,
    create_inspector
);
callback_setter!(ulViewSetBeginLoadingCallback, LoadCallback, begin_loading);
callback_setter!(ulViewSetFinishLoadingCallback, LoadCallback, finish_loading);
callback_setter!(
    ulViewSetFailLoadingCallback,
    FailLoadingCallback,
    fail_loading
);
callback_setter!(
    ulViewSetWindowObjectReadyCallback,
    LoadCallback,
    window_ready
);
callback_setter!(ulViewSetDOMReadyCallback, LoadCallback, dom_ready);
callback_setter!(ulViewSetUpdateHistoryCallback, ViewCallback, update_history);
callback_setter!(ulViewSetPageSettledCallback, SettledCallback, page_settled);
callback_setter!(ulViewSetRequestCloseCallback, ViewCallback, request_close);
callback_setter!(
    ulViewSetDownloadNextIdCallback,
    DownloadNextIdCallback,
    download_next_id
);
callback_setter!(
    ulViewSetDownloadRequestCallback,
    DownloadRequestCallback,
    download_request
);
callback_setter!(
    ulViewSetDownloadBeginCallback,
    DownloadBeginCallback,
    download_begin
);
callback_setter!(
    ulViewSetDownloadReceiveDataCallback,
    DownloadDataCallback,
    download_data
);
callback_setter!(
    ulViewSetDownloadFinishCallback,
    DownloadIdCallback,
    download_finish
);
callback_setter!(
    ulViewSetDownloadFailCallback,
    DownloadIdCallback,
    download_fail
);
callback_setter!(
    ulViewSetNetworkRequestCallback,
    NetworkRequestCallback,
    network_request
);

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewSetNeedsPaint(view: ULView, needs_paint: bool) {
    if let Some(view) = unsafe { view.as_mut() } {
        view.needs_paint = needs_paint;
    }
}

/// # Safety
/// `view` must be live. `max_render_fps` is intentionally not used to throttle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewGetNeedsPaint(view: ULView) -> bool {
    unsafe { view.as_ref() }.is_some_and(|view| view.visible && view.needs_paint)
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewSetVisible(view: ULView, visible: bool) {
    if let Some(view) = unsafe { view.as_mut() } {
        view.visible = visible;
        if visible {
            view.needs_paint = true;
        }
    }
}

/// # Safety
/// `view` must be live and mutable. The value is informational, not a frame limiter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewSetMaxRenderFps(view: ULView, fps: u32) {
    if let Some(view) = unsafe { view.as_mut() } {
        view.max_render_fps = fps;
        view.config.max_render_fps = fps;
    }
}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewSetPreferredColorScheme(view: ULView, scheme: i32) {
    if let Some(view) = unsafe { view.as_mut() } {
        if matches!(
            scheme,
            COLOR_SCHEME_AUTO | COLOR_SCHEME_LIGHT | COLOR_SCHEME_DARK
        ) {
            view.config.preferred_color_scheme = scheme;
            view.needs_paint = true;
        }
    }
}

/// # Safety
/// `view` must be live. Inspector assets are outside the fallback backend.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewCreateLocalInspectorView(_view: ULView) {}

/// # Safety
/// `view` must be live and mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewSetCompositorDebugInfoEnabled(view: ULView, enabled: bool) {
    if let Some(view) = unsafe { view.as_mut() } {
        view.config.enable_compositor_debug_info = enabled;
    }
}

/// # Safety
/// `view` must be live. Downloads are not initiated by the fallback backend.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulViewCancelDownload(_view: ULView, _id: u32) {}

#[cfg(not(any(feature = "http", feature = "https")))]
fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(not(feature = "html"))]
mod fallback {
    use super::*;

    fn decode_entities(value: &str) -> String {
        let mut result = String::with_capacity(value.len());
        let mut rest = value;
        while let Some(start) = rest.find('&') {
            result.push_str(&rest[..start]);
            let Some(end_relative) = rest[start..].find(';') else {
                result.push_str(&rest[start..]);
                return result;
            };
            let end = start + end_relative;
            if end - start > 16 {
                result.push('&');
                rest = &rest[start + 1..];
                continue;
            }
            let entity = &rest[start + 1..end];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some('\u{00a0}'),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..].parse().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(decoded) = decoded {
                result.push(decoded);
            } else {
                result.push_str(&rest[start..=end]);
            }
            rest = &rest[end + 1..];
        }
        result.push_str(rest);
        result
    }

    fn tag_name(tag: &str) -> String {
        let tag = tag
            .trim_start_matches('<')
            .trim_start_matches(['/', '!', '?'])
            .trim_start();
        let end = tag
            .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
            .unwrap_or(tag.len());
        tag[..end].to_ascii_lowercase()
    }

    fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let lower = tag.to_ascii_lowercase();
        let mut offset = 0;
        while let Some(relative) = lower[offset..].find(name) {
            let start = offset + relative;
            let before_ok = start == 0 || !lower.as_bytes()[start - 1].is_ascii_alphanumeric();
            let after = start + name.len();
            let after_ok = lower[after..].trim_start().starts_with('=');
            if before_ok && after_ok {
                let whitespace = after + lower[after..].find('=')?;
                let value_start_relative = after + (whitespace - after) + 1;
                let original = &tag[value_start_relative..];
                let trimmed = original.trim_start();
                let skipped = original.len() - trimmed.len();
                let value_start = value_start_relative + skipped;
                if let Some(quoted) = tag[value_start..].strip_prefix('"') {
                    let len = quoted.find('"')?;
                    return Some(&quoted[..len]);
                }
                if let Some(quoted) = tag[value_start..].strip_prefix('\'') {
                    let len = quoted.find('\'')?;
                    return Some(&quoted[..len]);
                }
                let unquoted = &tag[value_start..];
                let len = unquoted
                    .find(|c: char| c.is_ascii_whitespace() || c == '>')
                    .unwrap_or(unquoted.len());
                return Some(&unquoted[..len]);
            }
            offset = after;
            if offset >= lower.len() {
                break;
            }
        }
        None
    }

    pub(super) fn parse_color(value: &str) -> Option<[u8; 4]> {
        let value = value.trim().to_ascii_lowercase();
        let named = match value.as_str() {
            "white" => Some([255, 255, 255, 255]),
            "black" => Some([0, 0, 0, 255]),
            "red" => Some([255, 0, 0, 255]),
            "green" => Some([0, 128, 0, 255]),
            "blue" => Some([0, 0, 255, 255]),
            "yellow" => Some([255, 255, 0, 255]),
            "gray" | "grey" => Some([128, 128, 128, 255]),
            "lightgray" | "lightgrey" => Some([211, 211, 211, 255]),
            "darkgray" | "darkgrey" => Some([64, 64, 64, 255]),
            "orange" => Some([255, 165, 0, 255]),
            "purple" => Some([128, 0, 128, 255]),
            "transparent" => Some([0, 0, 0, 0]),
            _ => None,
        };
        if named.is_some() {
            return named;
        }
        if let Some(hex) = value.strip_prefix('#') {
            let expand = |text: &str| -> Option<u8> {
                let value = u8::from_str_radix(text, 16).ok()?;
                if text.len() == 1 {
                    Some(value * 17)
                } else {
                    Some(value)
                }
            };
            return match hex.len() {
                3 => Some([
                    expand(&hex[0..1])?,
                    expand(&hex[1..2])?,
                    expand(&hex[2..3])?,
                    255,
                ]),
                4 => Some([
                    expand(&hex[0..1])?,
                    expand(&hex[1..2])?,
                    expand(&hex[2..3])?,
                    expand(&hex[3..4])?,
                ]),
                6 => Some([
                    expand(&hex[0..2])?,
                    expand(&hex[2..4])?,
                    expand(&hex[4..6])?,
                    255,
                ]),
                8 => Some([
                    expand(&hex[0..2])?,
                    expand(&hex[2..4])?,
                    expand(&hex[4..6])?,
                    expand(&hex[6..8])?,
                ]),
                _ => None,
            };
        }
        if let Some(arguments) = value.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
            let channels: Vec<&str> = arguments.split(',').collect();
            if channels.len() == 3 {
                let mut color = [0, 0, 0, 255];
                for (index, channel) in channels.iter().enumerate() {
                    color[index] = if let Some(percent) = channel.trim().strip_suffix('%') {
                        (percent.trim().parse::<f32>().ok()?.clamp(0.0, 100.0) * 2.55).round() as u8
                    } else {
                        channel.trim().parse::<u8>().ok()?
                    };
                }
                return Some(color);
            }
        }
        None
    }

    fn parse_background(html: &str) -> Option<[u8; 4]> {
        let lower = html.to_ascii_lowercase();
        let mut offset = 0;
        while let Some(relative) = lower[offset..].find("<body") {
            let start = offset + relative;
            let end = lower[start..].find('>').map(|end| start + end + 1)?;
            let tag = &html[start..end];
            if let Some(style) = attribute(tag, "style") {
                for declaration in style.split(';') {
                    if let Some((name, value)) = declaration.split_once(':') {
                        let name = name.trim().to_ascii_lowercase();
                        if matches!(name.as_str(), "background" | "background-color") {
                            if let Some(color) = parse_color(value) {
                                return Some(color);
                            }
                        }
                    }
                }
            }
            if let Some(color) = attribute(tag, "bgcolor").and_then(parse_color) {
                return Some(color);
            }
            offset = end;
            if offset >= lower.len() {
                break;
            }
        }
        None
    }

    pub(super) fn parse_document(html: &str, base: ULColor) -> Document {
        let mut title = String::new();
        let mut text = String::new();
        let mut blocks = Vec::new();
        let mut stack: Vec<String> = Vec::new();
        let mut cursor = 0;
        let mut current_block: Option<usize> = None;
        let mut heading_depth = 0;
        let mut preformatted_depth = 0;
        let mut title_start = None;
        let mut title_end = None;

        while cursor < html.len() {
            let Some(relative) = html[cursor..].find('<') else {
                append_text(
                    &html[cursor..],
                    &mut stack,
                    &mut text,
                    &mut blocks,
                    &mut current_block,
                    heading_depth,
                    preformatted_depth,
                );
                break;
            };
            let start = cursor + relative;
            append_text(
                &html[cursor..start],
                &mut stack,
                &mut text,
                &mut blocks,
                &mut current_block,
                heading_depth,
                preformatted_depth,
            );
            let Some(relative_end) = html[start..].find('>') else {
                break;
            };
            let end = start + relative_end + 1;
            let tag = &html[start..end];
            let lower = tag.to_ascii_lowercase();
            let closing = lower.starts_with("</");
            let name = tag_name(&lower).to_string();
            if name == "--" {
                if let Some(comment_end) = html[start + 4..].find("-->") {
                    cursor = start + 4 + comment_end + 3;
                    continue;
                }
                break;
            }
            match name.as_str() {
                "script" | "style" | "noscript" if !closing => {
                    let closing_tag = format!("</{name}");
                    let remainder = html[end..].to_ascii_lowercase();
                    cursor = remainder
                        .find(&closing_tag)
                        .and_then(|position| {
                            let close_start = end + position;
                            html[close_start..]
                                .find('>')
                                .map(|close_end| close_start + close_end + 1)
                        })
                        .unwrap_or(html.len());
                    continue;
                }
                "title" if closing => {
                    title_end = Some(start);
                    current_block = None;
                }
                "title" => {
                    title_start = Some(end);
                    current_block = None;
                }
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    heading_depth = if closing {
                        heading_depth.saturating_sub(1)
                    } else {
                        heading_depth + 1
                    };
                    current_block = None;
                }
                "pre" => {
                    preformatted_depth = if closing {
                        preformatted_depth.saturating_sub(1)
                    } else {
                        preformatted_depth + 1
                    };
                    current_block = None;
                }
                "p" | "div" | "section" | "article" | "header" | "footer" | "li" | "ul" | "ol"
                | "body" | "br" | "tr" | "table" | "blockquote" => current_block = None,
                _ => {}
            }
            if closing {
                if let Some(index) = stack.iter().rposition(|open| open == &name) {
                    stack.truncate(index);
                }
            } else if !lower.trim_end().ends_with("/>") {
                stack.push(name);
            }
            cursor = end;
        }

        if let (Some(start), Some(end)) = (title_start, title_end) {
            if let Some(value) = html.get(start..end) {
                title = decode_entities(value.trim());
            }
        }
        if text.trim().is_empty() {
            let fallback = if html.trim().is_empty() {
                ""
            } else {
                html.trim()
            };
            if !fallback.is_empty() {
                text = decode_entities(fallback);
            }
        }
        let base = base.to_rgba8().unwrap_or([255, 255, 255, 255]);
        Document {
            title,
            text,
            background: parse_background(html),
            foreground: if base[0] as u16 + base[1] as u16 + (base[2] as u16) < 192 {
                [255, 255, 255, 255]
            } else {
                [24, 24, 24, 255]
            },
            blocks,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn append_text(
        source: &str,
        stack: &[String],
        text: &mut String,
        blocks: &mut Vec<Block>,
        current_block: &mut Option<usize>,
        heading_depth: usize,
        preformatted_depth: usize,
    ) {
        if stack
            .iter()
            .any(|tag| matches!(tag.as_str(), "script" | "style" | "noscript"))
        {
            return;
        }
        let decoded = decode_entities(source);
        let normalized = if preformatted_depth > 0 {
            decoded
        } else {
            decoded.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        if normalized.trim().is_empty() {
            return;
        }
        if current_block.is_none() {
            if !text.is_empty() {
                text.push_str(if preformatted_depth > 0 { "\n" } else { "\n\n" });
            }
            *current_block = Some(blocks.len());
            blocks.push(Block {
                text_start: text.len(),
                text_end: text.len(),
                heading: heading_depth > 0,
                preformatted: preformatted_depth > 0,
            });
        }
        let block = &mut blocks[current_block.unwrap()];
        if block.text_end != text.len() && !text.ends_with(char::is_whitespace) {
            text.push(' ');
        }
        text.push_str(&normalized);
        block.text_end = text.len();
    }

    pub(super) fn rgba_from_config(color: ULColor, transparent: bool) -> [u8; 4] {
        if transparent {
            return [0, 0, 0, 0];
        }
        let color = color.to_rgba8().unwrap_or([255, 255, 255, 255]);
        if transparent {
            return [0, 0, 0, 0];
        }
        let alpha = color[3] as u32;
        let blend = |channel: u8| -> u8 {
            ((channel as u32 * alpha + 255 * (255 - alpha) + 127) / 255) as u8
        };
        [blend(color[0]), blend(color[1]), blend(color[2]), 255]
    }

    pub(super) fn rasterize(
        document: &Document,
        width: u32,
        height: u32,
        font_size: u32,
        scroll_x: i32,
        scroll_y: i32,
    ) -> Vec<u8> {
        let base = [255, 255, 255, 255];
        let background = document.background.unwrap_or(base);
        let foreground = if background[3] == 0 {
            document.foreground
        } else if background[0] as u16 + background[1] as u16 + (background[2] as u16) < 192 {
            [255, 255, 255, 255]
        } else {
            document.foreground
        };
        let mut pixels = vec![0; width as usize * height as usize * 4];
        fill_rect(
            &mut pixels,
            width,
            height,
            0,
            0,
            width as i32,
            height as i32,
            background,
        );
        let margin = 16u32.min(width / 4);
        let usable_width = width.saturating_sub(margin * 2).max(1);
        let font_size = font_size.clamp(8, 64);
        let normal_width = (font_size / 2).max(5);
        let normal_height = (font_size * 7 / 8).max(8);
        let mut y = margin as i32 - scroll_y;
        for block in &document.blocks {
            let Some(text) = document.text.get(block.text_start..block.text_end) else {
                continue;
            };
            let scale = if block.heading { 2 } else { 1 };
            let glyph_width = normal_width * scale;
            let glyph_height = normal_height * scale;
            let columns = (usable_width / glyph_width.max(1)).max(1) as usize;
            let content_width = usable_width as usize / glyph_width as usize * glyph_width as usize;
            let block_x = margin as i32 - scroll_x;
            let mut line_y = y;
            for (line_index, line) in wrap_text(text, columns, block.preformatted)
                .iter()
                .enumerate()
            {
                let draw_line_y = line_y;
                for (character_index, character) in line.chars().take(columns).enumerate() {
                    let x = block_x + (character_index * glyph_width as usize) as i32;
                    draw_glyph(
                        &mut pixels,
                        width,
                        height,
                        x,
                        draw_line_y,
                        glyph_width,
                        glyph_height,
                        character,
                        foreground,
                    );
                }
                line_y += (glyph_height + font_size / 2) as i32;
                let _ = line_index;
                if line_y > height as i32 + glyph_height as i32 {
                    break;
                }
            }
            if !text.is_empty() {
                // A restrained heading rule makes heading blocks visibly distinct.
                if block.heading {
                    fill_rect(
                        &mut pixels,
                        width,
                        height,
                        block_x,
                        y - 4,
                        (block_x + content_width as i32).max(block_x),
                        y - 2,
                        foreground,
                    );
                }
            }
            y = line_y + font_size as i32;
            if y > height as i32 + font_size as i32 * 4 {
                break;
            }
        }
        pixels
    }

    fn wrap_text(text: &str, columns: usize, preformatted: bool) -> Vec<String> {
        let mut lines = Vec::new();
        for source_line in text.split('\n') {
            if preformatted {
                let mut current = String::new();
                for character in source_line.chars() {
                    current.push(character);
                    if current.chars().count() == columns {
                        lines.push(std::mem::take(&mut current));
                    }
                }
                lines.push(current);
                continue;
            }
            let mut current = String::new();
            let mut length = 0;
            for word in source_line.split_whitespace() {
                let word_length = word.chars().count();
                if length > 0 && length + 1 + word_length > columns {
                    lines.push(std::mem::take(&mut current));
                    length = 0;
                }
                if !current.is_empty() {
                    current.push(' ');
                    length += 1;
                }
                if word_length <= columns {
                    current.push_str(word);
                    length += word_length;
                } else {
                    for character in word.chars() {
                        if length == columns {
                            lines.push(std::mem::take(&mut current));
                            length = 0;
                        }
                        current.push(character);
                        length += 1;
                    }
                }
            }
            lines.push(current);
        }
        lines
    }

    fn fill_rect(
        pixels: &mut [u8],
        width: u32,
        height: u32,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        color: [u8; 4],
    ) {
        let left = left.clamp(0, width as i32) as u32;
        let right = right.clamp(0, width as i32) as u32;
        let top = top.clamp(0, height as i32) as u32;
        let bottom = bottom.clamp(0, height as i32) as u32;
        if left >= right || top >= bottom {
            return;
        }
        // BGRA8 with premultiplied color channels.
        let pixel = [
            ((color[2] as u16 * color[3] as u16 + 127) / 255) as u8,
            ((color[1] as u16 * color[3] as u16 + 127) / 255) as u8,
            ((color[0] as u16 * color[3] as u16 + 127) / 255) as u8,
            color[3],
        ];
        for y in top..bottom {
            for x in left..right {
                let index = (y as usize * width as usize + x as usize) * 4;
                pixels[index..index + 4].copy_from_slice(&pixel);
            }
        }
    }

    // A tiny deterministic 5x7-inspired vector/block alphabet. It provides real,
    // legible-ish ink without a font dependency, not typographic text rendering.
    fn draw_glyph(
        pixels: &mut [u8],
        width: u32,
        height: u32,
        x: i32,
        y: i32,
        glyph_width: u32,
        glyph_height: u32,
        character: char,
        color: [u8; 4],
    ) {
        if character.is_whitespace() {
            return;
        }
        let code = character.to_ascii_uppercase() as u32;
        let rows = 7u32;
        let columns = 5u32;
        let cell_width = (glyph_width / columns).max(1);
        let cell_height = (glyph_height / rows).max(1);
        for row in 0..rows {
            for column in 0..columns {
                let border = row == 0 || row == rows - 1 || column == 0 || column == columns - 1;
                let bit = ((code.rotate_left(row) >> (column % 24)) ^ code ^ row * 31) & 1 != 0;
                let stem = column == 0 || ((code as u8).is_ascii_alphabetic() && row == 3);
                if stem || (border && bit) || (bit && (row + column + code) % 3 == 0) {
                    let left = x + (column * glyph_width / columns) as i32;
                    let right = x + ((column + 1) * glyph_width / columns) as i32;
                    let top = y + (row * glyph_height / rows) as i32;
                    let bottom = y + ((row + 1) * glyph_height / rows) as i32;
                    fill_rect(
                        pixels,
                        width,
                        height,
                        left,
                        top,
                        right.max(left + cell_width as i32),
                        bottom.max(top + cell_height as i32),
                        color,
                    );
                }
            }
        }
    }
}

#[cfg(not(feature = "html"))]
use fallback::{parse_color, parse_document, rasterize, rgba_from_config};

#[cfg(not(feature = "html"))]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_html_has_real_pixels_and_history() {
        let renderer = ulCreateRenderer(ptr::null_mut());
        let config = crate::config::ulCreateViewConfig();
        let view = unsafe { ulCreateView(renderer, 160, 100, config, ptr::null_mut()) };
        assert!(!view.is_null());
        let html = owned_string(
            "<html><head><title>Hello</title></head><body style='background:#204060'><h1>Hello</h1><p>Some visible text.</p></body></html>",
        );
        unsafe {
            ulViewLoadHTML(view, html);
            ulRender(renderer);
            assert_eq!(crate::string::string(ulViewGetTitle(view)), "Hello");
            assert!(ulViewCanGoBack(view) == false);
            let surface = ulViewGetSurface(view);
            let bitmap = crate::bitmap::ulBitmapSurfaceGetBitmap(surface);
            let pixels = std::slice::from_raw_parts(
                crate::bitmap::ulBitmapLockPixels(bitmap).cast::<u8>(),
                crate::bitmap::ulBitmapGetSize(bitmap),
            );
            assert!(pixels.iter().any(|&pixel| pixel != 0));
            assert!(pixels.chunks_exact(4).any(|pixel| pixel[0] > pixel[2]));
            crate::string::ulDestroyString(html);
            ulDestroyView(view);
            ulDestroyRenderer(renderer);
            crate::config::ulDestroyViewConfig(config);
        }
    }

    #[test]
    fn callbacks_can_replace_and_recursively_destroy() {
        struct State {
            renderer: ULRenderer,
            view: ULView,
            replacements: usize,
            destructions: usize,
        }
        unsafe extern "C" fn replace(
            data: *mut c_void,
            view: ULView,
            _: u64,
            _: bool,
            _: ULString,
        ) {
            let state = unsafe { &mut *data.cast::<State>() };
            state.replacements += 1;
            unsafe {
                ulViewSetBeginLoadingCallback(view, Some(noop), data, None);
            }
        }
        unsafe extern "C" fn noop(_: *mut c_void, _: ULView, _: u64, _: bool, _: ULString) {}
        unsafe extern "C" fn destroy(data: *mut c_void) {
            let state = unsafe { &mut *data.cast::<State>() };
            state.destructions += 1;
            unsafe {
                ulDestroyView(state.view);
                ulDestroyRenderer(state.renderer);
            }
        }
        let renderer = ulCreateRenderer(ptr::null_mut());
        let config = crate::config::ulCreateViewConfig();
        let view = unsafe { ulCreateView(renderer, 40, 30, config, ptr::null_mut()) };
        let state = Box::into_raw(Box::new(State {
            renderer,
            view,
            replacements: 0,
            destructions: 0,
        }));
        unsafe {
            ulViewSetBeginLoadingCallback(view, Some(replace), state.cast(), Some(destroy));
            let html = owned_string("<title>deferred destruction</title>");
            ulViewLoadHTML(view, html);
            crate::string::ulDestroyString(html);
            assert_eq!((*state).replacements, 1);
            assert_eq!((*state).destructions, 1);
            drop(Box::from_raw(state));
            crate::config::ulDestroyViewConfig(config);
        }
    }

    #[test]
    fn posted_task_can_destroy_renderer_and_view() {
        struct State {
            renderer: ULRenderer,
            view: ULView,
            task_runs: usize,
            destructions: usize,
        }
        unsafe extern "C" fn destroy(data: *mut c_void) {
            let state = unsafe { &mut *data.cast::<State>() };
            state.destructions += 1;
            unsafe {
                ulDestroyView(state.view);
                ulDestroyRenderer(state.renderer);
            }
        }
        unsafe extern "C" fn run(data: *mut c_void) {
            let state = unsafe { &mut *data.cast::<State>() };
            state.task_runs += 1;
            unsafe {
                ulDestroyRenderer(state.renderer);
                ulDestroyView(state.view);
            }
        }
        let renderer = ulCreateRenderer(ptr::null_mut());
        let config = crate::config::ulCreateViewConfig();
        let view = unsafe { ulCreateView(renderer, 40, 30, config, ptr::null_mut()) };
        let state = Box::into_raw(Box::new(State {
            renderer,
            view,
            task_runs: 0,
            destructions: 0,
        }));
        unsafe {
            ulViewSetBeginLoadingCallback(view, None, state.cast(), Some(destroy));
            ulRendererPostTask(renderer, Some(run), state.cast(), None);
            ulUpdate(renderer);
            assert_eq!((*state).task_runs, 1);
            assert_eq!((*state).destructions, 1);
            drop(Box::from_raw(state));
            crate::config::ulDestroyViewConfig(config);
        }
    }

    #[test]
    fn parses_colors_and_entities_without_scripts() {
        assert_eq!(parse_color("#abc"), Some([170, 187, 204, 255]));
        assert_eq!(parse_color("rgb(1, 2, 3)"), Some([1, 2, 3, 255]));
        let document = parse_document(
            "<title>A &amp; B</title><style>bad</style><p>x &lt; y</p>",
            ULColor::default(),
        );
        assert_eq!(document.title, "A & B");
        assert_eq!(document.text, "A & B\n\nx < y");
    }
}
