#![cfg(all(feature = "html", feature = "javascript"))]

use std::ffi::CStr;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use neo_ultralight::events::{ulCreateMouseEvent, ulDestroyMouseEvent};
use neo_ultralight::types::{ULString, ULView};
use neo_ultralight::{bitmap, config, string, view};

unsafe extern "C" fn destroy_view_from_console(
    data: *mut std::ffi::c_void,
    view: ULView,
    _: i32,
    _: i32,
    _: ULString,
    _: u32,
    _: u32,
    _: ULString,
) {
    assert_eq!(data.cast::<std::ffi::c_void>(), view.cast());
    DESTRUCTIONS.fetch_add(1, Ordering::SeqCst);
    unsafe { view::ulDestroyView(view) };
}

static DESTRUCTIONS: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    renderer: neo_ultralight::types::ULRenderer,
    view: ULView,
    config: neo_ultralight::types::ULViewConfig,
}

impl Fixture {
    fn new() -> Self {
        let renderer = view::ulCreateRenderer(ptr::null_mut());
        let config = config::ulCreateViewConfig();
        // SAFETY: both handles are live for the duration of view creation.
        let view = unsafe { view::ulCreateView(renderer, 240, 160, config, ptr::null_mut()) };
        assert!(!renderer.is_null() && !view.is_null());
        Self { renderer, view, config }
    }

    fn evaluate(&self, source: &str) -> String {
        // SAFETY: the byte slice remains valid for the duration of the copy.
        let source = unsafe { string::ulCreateStringUTF8(source.as_ptr().cast(), source.len()) };
        let mut exception: ULString = ptr::null_mut();
        // SAFETY: all handles are live and exception is a writable out-pointer.
        let result = unsafe { view::ulViewEvaluateScript(self.view, source, &mut exception) };
        let error = unsafe { copy_string(exception) };
        assert!(error.is_empty(), "JavaScript failed: {error}");
        let result = unsafe { copy_string(result) };
        // SAFETY: the script argument was copied and is owned by this helper.
        unsafe { string::ulDestroyString(source) };
        result
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // SAFETY: each owned handle is released exactly once.
        unsafe {
            view::ulDestroyView(self.view);
            view::ulDestroyRenderer(self.renderer);
            config::ulDestroyViewConfig(self.config);
        }
    }
}

/// # Safety
/// `value` must be null or a live borrowed ULString.
unsafe fn copy_string(value: ULString) -> String {
    if value.is_null() {
        return String::new();
    }
    // SAFETY: guaranteed by the caller; the returned bytes are copied at once.
    let bytes = unsafe { CStr::from_ptr(string::ulStringGetData(value)) };
    bytes.to_string_lossy().into_owned()
}

#[test]
fn browser_globals_nodes_events_and_timers_work() {
    let fixture = Fixture::new();
    let html = r#"<!doctype html><html><head><title>DOM</title></head>
        <body><main id="root" class="screen"><button id="go">Go</button></main></body></html>"#;
    // SAFETY: the View copies this valid UTF-8 string.
    let html = unsafe { string::ulCreateStringUTF8(html.as_ptr().cast(), html.len()) };
    // SAFETY: both handles are live.
    unsafe {
        view::ulViewLoadHTML(fixture.view, html);
        string::ulDestroyString(html);
        view::ulRender(fixture.renderer);
    }

    let result = fixture.evaluate(r#"
        const root = document.getElementById('root');
        const button = root.querySelector('#go');
        const added = document.createElement('span');
        added.id = 'added';
        added.classList.add('message');
        added.style.backgroundColor = '#123456';
        added.dataset.testValue = 'ok';
        added.appendChild(document.createTextNode('Hello'));
        root.appendChild(added);
        button.addEventListener('click', event => {
            added.textContent = event.type + ':' + event.target.id;
        });
        window.clicks = 0;
        setTimeout(() => window.clicks++, 0);
        setInterval(() => window.intervalCount = (window.intervalCount || 0) + 1, 0);
        setTimeout(() => window.nonFiniteTimers = 2, Infinity);
        setTimeout(() => window.nonFiniteTimers++, NaN);
        const afterTimer = document.createElement('i');
        afterTimer.textContent = 'timer-node';
        [
            window === globalThis,
            document.documentElement.tagName,
            document.body === root.parentNode,
            button.textContent,
            root.children.length,
            root.lastChild === added,
            added.textContent,
            added.className,
            added.style.backgroundColor,
            added.dataset.testValue,
            getComputedStyle(added).backgroundColor,
            new TextEncoder().encode('你好').length,
            atob(btoa('bytes')),
            document.title,
            document.readyState,
            typeof requestAnimationFrame,
            typeof MutationObserver
        ].join('|')
    "#);
    assert_eq!(
        result,
        "true|HTML|true|Go|2|true|Hello|message|#123456|ok|#123456|6|bytes|DOM|complete|function|function"
    );
    // Direct C API evaluation must also commit the DOM dirty flag.
    assert!(unsafe { view::ulViewGetNeedsPaint(fixture.view) });
    unsafe { view::ulRender(fixture.renderer) };
    assert!(!unsafe { view::ulViewGetNeedsPaint(fixture.view) });

    // SAFETY: renderer and view are live; zero-delay timers are pumped by update.
    unsafe { view::ulUpdate(fixture.renderer) };
    assert_eq!(fixture.evaluate("window.clicks + ':' + window.intervalCount + ':' + window.nonFiniteTimers"), "1:1:3");
    assert_eq!(fixture.evaluate("afterTimer.textContent"), "timer-node");
    // Interval callbacks survive their first dispatch.
    unsafe { view::ulUpdate(fixture.renderer) };
    assert_eq!(fixture.evaluate("window.intervalCount"), "2");

    // Native input is hit-tested and dispatched through the DOM event path.
    let rect = fixture.evaluate("JSON.stringify(document.getElementById('go').getBoundingClientRect())");
    assert!(!rect.is_empty());
    let x: i32 = rect.split("\"x\":").nth(1).and_then(|v| v.split(',').next()).and_then(|v| v.parse::<f64>().ok()).unwrap_or(5.0) as i32;
    let y: i32 = rect.split("\"y\":").nth(1).and_then(|v| v.split(',').next()).and_then(|v| v.parse::<f64>().ok()).unwrap_or(5.0) as i32;
    for kind in [1, 2] {
        // SAFETY: this creates one owned event for each dispatch.
        let event = ulCreateMouseEvent(kind, x + 1, y + 1, 1);
        unsafe {
            view::ulViewFireMouseEvent(fixture.view, event);
            ulDestroyMouseEvent(event);
        }
    }
    assert_eq!(fixture.evaluate("document.getElementById('added').textContent"), "click:go");
}

#[test]
fn mutations_refresh_styles_and_retain_detached_nodes() {
    let fixture = Fixture::new();
    let html = r#"<html><head><style>.on { display: block; background: #ff0000; }</style></head>
        <body><div id="target" class="off"><b>old</b></div></body></html>"#;
    // SAFETY: the View copies this valid UTF-8 string.
    let html = unsafe { string::ulCreateStringUTF8(html.as_ptr().cast(), html.len()) };
    unsafe {
        view::ulViewLoadHTML(fixture.view, html);
        string::ulDestroyString(html);
        view::ulRender(fixture.renderer);
    }
    let result = fixture.evaluate(r#"
        const target = document.getElementById('target');
        target.className = 'on';
        const computed = getComputedStyle(target).display;
        target.innerHTML = '<span id="replacement">new &amp; safe</span>';
        const replacement = target.firstChild;
        const fragment = document.createDocumentFragment();
        const detached = document.createElement('em');
        detached.textContent = 'detached';
        fragment.appendChild(detached);
        const before = detached.textContent;
        target.appendChild(fragment);
        [computed, target.childNodes.length, replacement.textContent, before, detached.textContent,
         detached.isConnected, fragment.childNodes.length, target.querySelector('em') === detached].join('|')
    "#);
    assert_eq!(result, "block|2|new & safe|detached|detached|true|0|true");
    assert!(unsafe { view::ulViewGetNeedsPaint(fixture.view) });

    let surface = unsafe { view::ulViewGetSurface(fixture.view) };
    let bitmap = unsafe { bitmap::ulBitmapSurfaceGetBitmap(surface) };
    let pixels = unsafe { bitmap::ulBitmapLockPixels(bitmap) }.cast::<u8>();
    let size = unsafe { bitmap::ulBitmapGetSize(bitmap) };
    // SAFETY: the bitmap is locked and owns `size` readable bytes.
    let before = unsafe { std::slice::from_raw_parts(pixels, size) }.to_vec();
    unsafe {
        bitmap::ulBitmapUnlockPixels(bitmap);
        view::ulRender(fixture.renderer);
    }
    let pixels = unsafe { bitmap::ulBitmapLockPixels(bitmap) }.cast::<u8>();
    let after = unsafe { std::slice::from_raw_parts(pixels, size) }.to_vec();
    unsafe { bitmap::ulBitmapUnlockPixels(bitmap) };
    assert_ne!(before, after, "DOM writes must change the rendered bitmap");
}

#[test]
fn hidden_mutation_text_and_event_boundaries_work() {
    let fixture = Fixture::new();
    let html = r#"<html><body><div id="hidden" style="display:none"><b>old</b></div>
        <div id="text">A<br>B<p>C</p></div></body></html>"#;
    let html = unsafe { string::ulCreateStringUTF8(html.as_ptr().cast(), html.len()) };
    unsafe {
        view::ulViewLoadHTML(fixture.view, html);
        string::ulDestroyString(html);
        view::ulRender(fixture.renderer);
    }
    let result = fixture.evaluate(r#"
        document.getElementById('hidden').textContent = 'safe';
        const text = document.getElementById('text');
        const before = text.innerText;
        text.innerText = 'first\r\nsecond';
        const after = text.innerText;
        const event = new Event('test', { bubbles: true });
        window.eventOrder = [];
        text.addEventListener('test', () => { window.eventOrder.push('capture'); event.stopPropagation(); }, true);
        text.addEventListener('test', () => window.eventOrder.push('target'));
        text.dispatchEvent(event);
        [before, after, window.eventOrder.join(','), document.getElementById('hidden').textContent].join('|')
    "#);
    assert_eq!(result, "A\nB\nC|first\nsecond|capture,target|safe");
}

unsafe extern "C" fn nested_evaluation_from_url(
    data: *mut std::ffi::c_void,
    view: ULView,
    _: ULString,
) {
    let nested = unsafe { &mut *data.cast::<String>() };
    let source = unsafe { string::ulCreateStringUTF8(nested.as_ptr().cast(), nested.len()) };
    let mut exception = ptr::null_mut();
    let result = unsafe { view::ulViewEvaluateScript(view, source, &mut exception) };
    assert_eq!(unsafe { copy_string(result) }, "inner");
    assert_eq!(unsafe { copy_string(exception) }, "");
    unsafe { string::ulDestroyString(source) };
    *nested = "unused".into();
}

unsafe extern "C" fn destroy_view_from_url(
    data: *mut std::ffi::c_void,
    view: ULView,
    _: ULString,
) {
    assert_eq!(data.cast::<std::ffi::c_void>(), view.cast());
    unsafe { view::ulDestroyView(view) };
}

#[test]
fn url_callbacks_preserve_script_results_and_defer_destruction() {
    let fixture = Fixture::new();
    let mut nested = "'inner'".to_owned();
    unsafe {
        view::ulViewSetChangeURLCallback(
            fixture.view,
            Some(nested_evaluation_from_url),
            ptr::from_mut(&mut nested).cast(),
            None,
        );
    }
    assert_eq!(fixture.evaluate("history.pushState(null, '', '#nested'); 'outer'"), "outer");
    assert_eq!(fixture.evaluate("'still valid'"), "still valid");
    unsafe { view::ulViewSetChangeURLCallback(fixture.view, None, ptr::null_mut(), None) };

    let fixture = Fixture::new();
    let renderer = fixture.renderer;
    let config = fixture.config;
    unsafe {
        view::ulViewSetChangeURLCallback(
            fixture.view,
            Some(destroy_view_from_url),
            fixture.view.cast(),
            None,
        );
    }
    let source = "history.replaceState(null, '', '#destroy'); 'unreachable'";
    let source = unsafe { string::ulCreateStringUTF8(source.as_ptr().cast(), source.len()) };
    let mut exception = ptr::null_mut();
    let result = unsafe { view::ulViewEvaluateScript(fixture.view, source, &mut exception) };
    assert!(result.is_null() && exception.is_null());
    unsafe { string::ulDestroyString(source) };
    std::mem::forget(fixture);
    unsafe {
        view::ulDestroyRenderer(renderer);
        config::ulDestroyViewConfig(config);
    }
}

struct RetirementState {
    view: ULView,
    evaluations: usize,
    exception: *mut ULString,
}

unsafe extern "C" fn evaluate_from_retired_callback(data: *mut std::ffi::c_void) {
    let state = unsafe { &mut *data.cast::<RetirementState>() };
    // The outer result and exception must not be published before this runs.
    assert!(unsafe { *state.exception }.is_null());
    state.evaluations += 1;
    let source = "'inner'";
    let source = unsafe { string::ulCreateStringUTF8(source.as_ptr().cast(), source.len()) };
    let mut exception = ptr::null_mut();
    let result = unsafe { view::ulViewEvaluateScript(state.view, source, &mut exception) };
    assert_eq!(unsafe { copy_string(result) }, "inner");
    assert_eq!(unsafe { copy_string(exception) }, "");
    unsafe { string::ulDestroyString(source) };
}

unsafe extern "C" fn destroy_view_from_retired_callback(data: *mut std::ffi::c_void) {
    RETIRED_DESTRUCTIONS.fetch_add(1, Ordering::SeqCst);
    unsafe { view::ulDestroyView(data.cast()) };
}

static RETIRED_DESTRUCTIONS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn unregister_console_from_console(
    _: *mut std::ffi::c_void,
    view: ULView,
    _: i32,
    _: i32,
    _: ULString,
    _: u32,
    _: u32,
    _: ULString,
) {
    unsafe {
        view::ulViewSetAddConsoleMessageCallback(view, None, ptr::null_mut(), None);
    }
}

#[test]
fn retired_callback_destructors_finish_before_script_results() {
    let fixture = Fixture::new();
    let mut exception = ptr::null_mut();
    let mut state = RetirementState {
        view: fixture.view,
        evaluations: 0,
        exception: ptr::from_mut(&mut exception),
    };
    unsafe {
        view::ulViewSetAddConsoleMessageCallback(
            fixture.view,
            Some(unregister_console_from_console),
            ptr::from_mut(&mut state).cast(),
            Some(evaluate_from_retired_callback),
        );
    }
    let source = "console.log('retire'); 'outer'";
    let source = unsafe { string::ulCreateStringUTF8(source.as_ptr().cast(), source.len()) };
    let result = unsafe { view::ulViewEvaluateScript(fixture.view, source, &mut exception) };
    assert_eq!(unsafe { copy_string(result) }, "outer");
    assert_eq!(unsafe { copy_string(exception) }, "");
    assert_eq!(state.evaluations, 1);
    unsafe { string::ulDestroyString(source) };
    assert_eq!(fixture.evaluate("'still valid'"), "still valid");

    let fixture = Fixture::new();
    let renderer = fixture.renderer;
    let config = fixture.config;
    unsafe {
        view::ulViewSetAddConsoleMessageCallback(
            fixture.view,
            Some(unregister_console_from_console),
            fixture.view.cast(),
            Some(destroy_view_from_retired_callback),
        );
    }
    let source = "console.log('retire'); 'unreachable'";
    let source = unsafe { string::ulCreateStringUTF8(source.as_ptr().cast(), source.len()) };
    let mut exception = ptr::null_mut();
    let result = unsafe { view::ulViewEvaluateScript(fixture.view, source, &mut exception) };
    assert!(result.is_null() && exception.is_null());
    assert_eq!(RETIRED_DESTRUCTIONS.swap(0, Ordering::SeqCst), 1);
    unsafe { string::ulDestroyString(source) };
    std::mem::forget(fixture);
    unsafe {
        view::ulDestroyRenderer(renderer);
        config::ulDestroyViewConfig(config);
    }
}

#[cfg(any(feature = "http", feature = "https"))]
#[test]
fn javascript_navigation_retains_the_calling_context() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    for trigger in ["ready", "timer", "click"] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}/next", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 1024];
            let _ = stream.read(&mut request).unwrap();
            let body = b"<html><head><title>Next</title></head><body>navigated</body></html>";
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
            stream.write_all(body).unwrap();
        });
        let fixture = Fixture::new();
        let html = "<html><body><button id='go'>Go</button></body></html>";
        let html = unsafe { string::ulCreateStringUTF8(html.as_ptr().cast(), html.len()) };
        unsafe {
            view::ulViewLoadHTML(fixture.view, html);
            string::ulDestroyString(html);
            view::ulRender(fixture.renderer);
        }
        let script = match trigger {
            "ready" => format!("document.addEventListener('DOMContentLoaded', () => {{ location.href = {url:?}; }}); 'ready'"),
            "timer" => format!("setTimeout(() => {{ location.href = {url:?}; setTimeout(() => window.oldTimer = true, 0); }}, 0); 'timer'"),
            _ => format!("document.getElementById('go').addEventListener('click', () => {{ location.href = {url:?}; }}); 'click'"),
        };
        assert_eq!(fixture.evaluate(&script), trigger);
        if trigger == "ready" {
            // Offline navigations retain their JS context, including listeners
            // registered on the document. Reload to fire DOMContentLoaded again.
            unsafe { view::ulViewReload(fixture.view) };
        }
        match trigger {
            "timer" => unsafe { view::ulUpdate(fixture.renderer) },
            "click" => {
                let rect = fixture.evaluate("JSON.stringify(document.getElementById('go').getBoundingClientRect())");
                let x: i32 = rect.split("\"x\":").nth(1).and_then(|v| v.split(',').next()).and_then(|v| v.parse::<f64>().ok()).unwrap_or(5.0) as i32;
                let y: i32 = rect.split("\"y\":").nth(1).and_then(|v| v.split(',').next()).and_then(|v| v.parse::<f64>().ok()).unwrap_or(5.0) as i32;
                for kind in [1, 2] {
                    let event = ulCreateMouseEvent(kind, x + 1, y + 1, 1);
                    unsafe {
                        view::ulViewFireMouseEvent(fixture.view, event);
                        ulDestroyMouseEvent(event);
                    }
                }
            }
            _ => {}
        }
        assert_eq!(fixture.evaluate("document.title + '|' + location.pathname"), "Next|/next");
        assert_eq!(fixture.evaluate("typeof window.oldTimer"), "undefined");
        server.join().unwrap();
    }
}

#[test]
fn event_and_timer_callbacks_defer_view_destruction() {
    unsafe extern "C" fn reset_console(view: ULView) {
        unsafe {
            view::ulViewSetAddConsoleMessageCallback(
                view,
                None,
                ptr::null_mut(),
                None,
            );
        }
    }
    for from_timer in [false, true] {
        let fixture = Fixture::new();
        let view_handle = fixture.view;
        let renderer = fixture.renderer;
        let config = fixture.config;
        let script = if from_timer {
            "setTimeout(() => { console.log('destroy'); console.log('still alive'); }, 0); ''"
        } else {
            "console.log('destroy'); console.log('still alive'); ''"
        };
        assert_eq!(fixture.evaluate(script), "");
        unsafe {
            view::ulViewSetAddConsoleMessageCallback(
                fixture.view,
                Some(destroy_view_from_console),
                view_handle.cast(),
                None,
            );
        }
        if from_timer {
            unsafe { view::ulUpdate(renderer) };
        } else {
            fixture.evaluate("console.log('destroy'); console.log('still alive')");
        }
        assert_eq!(DESTRUCTIONS.swap(0, Ordering::SeqCst), 1);
        // SAFETY: the View remains allocated after deferred destruction.
        unsafe { reset_console(fixture.view) };
        std::mem::forget(fixture);
        unsafe {
            view::ulDestroyRenderer(renderer);
            config::ulDestroyViewConfig(config);
        }
    }
}
