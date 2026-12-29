#![cfg(all(feature = "html", feature = "javascript"))]

use std::ffi::CStr;
use std::ptr;

use neo_ultralight::events::{ulCreateMouseEvent, ulDestroyMouseEvent};
use neo_ultralight::types::{ULString, ULView};
use neo_ultralight::{bitmap, config, string, view};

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
    assert_eq!(fixture.evaluate("window.clicks + ':' + window.intervalCount"), "1:1");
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
