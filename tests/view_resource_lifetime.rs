use core::ffi::c_void;
use std::ptr;

use neo_ultralight::types::{ULBitmapFormat, ULIntRect, ULRenderer, ULString, ULView};
use neo_ultralight::{bitmap, config, string, view};

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ULIntRect {
    ULIntRect {
        left,
        top,
        right,
        bottom,
    }
}

#[test]
fn default_backend_resize_replaces_borrowed_pixel_storage() {
    let renderer_config = config::ulCreateConfig();
    let renderer = view::ulCreateRenderer(renderer_config);
    let view_config = config::ulCreateViewConfig();
    // SAFETY: The renderer and view config are live; the default session is borrowed internally.
    let view_handle = unsafe { view::ulCreateView(renderer, 3, 2, view_config, ptr::null_mut()) };
    assert!(!renderer.is_null());
    assert!(!view_handle.is_null());

    // SAFETY: All handles are live. Surfaces and their bitmaps are borrowed, not owned by the test.
    unsafe {
        assert!(!view::ulViewIsAccelerated(view_handle));
        let surface = view::ulViewGetSurface(view_handle);
        assert!(!surface.is_null());
        let bitmap_handle = bitmap::ulBitmapSurfaceGetBitmap(surface);
        assert_eq!(bitmap::ulBitmapGetWidth(bitmap_handle), 3);
        assert_eq!(bitmap::ulBitmapGetHeight(bitmap_handle), 2);
        assert_eq!(bitmap::ulBitmapGetRowBytes(bitmap_handle), 12);
        assert_eq!(bitmap::ulBitmapGetSize(bitmap_handle), 24);
        assert_eq!(
            bitmap::ulBitmapGetFormat(bitmap_handle),
            ULBitmapFormat::Bgra8UnormSrgb
        );
        assert!(bitmap::ulBitmapOwnsPixels(bitmap_handle));

        let pixels = bitmap::ulBitmapLockPixels(bitmap_handle).cast::<u8>();
        assert!(!pixels.is_null());
        std::slice::from_raw_parts_mut(pixels, 24).fill(0xa5);
        bitmap::ulBitmapUnlockPixels(bitmap_handle);
        assert!(
            std::slice::from_raw_parts(pixels, 24)
                .iter()
                .all(|&byte| byte == 0xa5)
        );

        // Resizing a View invalidates its previous surface/bitmap borrows.
        view::ulViewResize(view_handle, 7, 5);
        assert_eq!(view::ulViewGetWidth(view_handle), 7);
        assert_eq!(view::ulViewGetHeight(view_handle), 5);
        let surface = view::ulViewGetSurface(view_handle);
        let bitmap_handle = bitmap::ulBitmapSurfaceGetBitmap(surface);
        assert_eq!(bitmap::ulSurfaceGetWidth(surface), 7);
        assert_eq!(bitmap::ulSurfaceGetHeight(surface), 5);
        assert_eq!(bitmap::ulSurfaceGetRowBytes(surface), 28);
        assert_eq!(bitmap::ulSurfaceGetSize(surface), 140);
        assert_eq!(bitmap::ulBitmapGetRowBytes(bitmap_handle), 28);
        assert_eq!(bitmap::ulBitmapGetSize(bitmap_handle), 140);
        let pixels = bitmap::ulBitmapLockPixels(bitmap_handle).cast::<u8>();
        assert!(
            std::slice::from_raw_parts(pixels, 140)
                .iter()
                .all(|&byte| byte == 0)
        );
        bitmap::ulBitmapUnlockPixels(bitmap_handle);

        // A View-owned surface stays in lockstep with its View. Repaint
        // immediately to catch a stale View-size / bitmap-size mismatch.
        bitmap::ulSurfaceResize(surface, 5, 4);
        let bitmap_handle = bitmap::ulBitmapSurfaceGetBitmap(surface);
        assert_eq!(view::ulViewGetWidth(view_handle), 5);
        assert_eq!(view::ulViewGetHeight(view_handle), 4);
        assert_eq!(bitmap::ulSurfaceGetWidth(surface), 5);
        assert_eq!(bitmap::ulSurfaceGetHeight(surface), 4);
        assert_eq!(bitmap::ulBitmapGetRowBytes(bitmap_handle), 20);
        assert_eq!(bitmap::ulBitmapGetSize(bitmap_handle), 80);
        view::ulViewSetNeedsPaint(view_handle, true);
        view::ulRender(renderer);
        assert_eq!(bitmap::ulBitmapGetSize(bitmap_handle), 80);

        view::ulViewResizeWithScale(view_handle, 9, 6, 2.0);
        assert_eq!(view::ulViewGetDeviceScale(view_handle), 2.0);
        let surface = view::ulViewGetSurface(view_handle);
        assert_eq!(bitmap::ulSurfaceGetWidth(surface), 9);
        assert_eq!(bitmap::ulSurfaceGetHeight(surface), 6);
        assert_eq!(bitmap::ulSurfaceGetSize(surface), 216);

        // An invalid View resize leaves the current borrowed surface usable.
        view::ulViewResize(view_handle, 0, 100);
        let surface = view::ulViewGetSurface(view_handle);
        assert_eq!(bitmap::ulSurfaceGetWidth(surface), 9);
        assert_eq!(bitmap::ulSurfaceGetHeight(surface), 6);

        // Do not destroy either borrowed bitmap or surface. Their View owns them.
        view::ulDestroyView(view_handle);
        view::ulDestroyRenderer(renderer);
    }
    // SAFETY: Both configs were copied by their consumers and remain owned by the test.
    unsafe {
        config::ulDestroyViewConfig(view_config);
        config::ulDestroyConfig(renderer_config);
    }
}

#[test]
fn default_surface_tracks_unions_and_clears_dirty_bounds() {
    let renderer = view::ulCreateRenderer(ptr::null_mut());
    let view_config = config::ulCreateViewConfig();
    // SAFETY: The renderer and view config are live for view creation.
    let view_handle = unsafe { view::ulCreateView(renderer, 20, 10, view_config, ptr::null_mut()) };
    assert!(!view_handle.is_null());

    // SAFETY: The View and its borrowed surface stay live throughout this block.
    unsafe {
        let surface = view::ulViewGetSurface(view_handle);
        assert!(!surface.is_null());
        assert_eq!(bitmap::ulSurfaceGetDirtyRectCount(surface), 0);
        assert_eq!(bitmap::ulSurfaceGetDirtyBounds(surface), ULIntRect::empty());

        let first = rect(2, 3, 6, 7);
        let second = rect(10, 1, 18, 4);
        bitmap::ulSurfaceSetDirtyBounds(surface, first);
        bitmap::ulSurfaceSetDirtyBounds(surface, second);
        assert_eq!(bitmap::ulSurfaceGetDirtyRectCount(surface), 2);
        assert_eq!(bitmap::ulSurfaceGetDirtyRect(surface, 0), first);
        assert_eq!(bitmap::ulSurfaceGetDirtyRect(surface, 1), second);
        assert_eq!(
            bitmap::ulSurfaceGetDirtyRect(surface, 2),
            ULIntRect::empty()
        );
        assert_eq!(bitmap::ulSurfaceGetDirtyBounds(surface), rect(2, 1, 18, 7));

        bitmap::ulSurfaceClearDirtyBounds(surface);
        assert_eq!(bitmap::ulSurfaceGetDirtyRectCount(surface), 0);
        assert_eq!(bitmap::ulSurfaceGetDirtyBounds(surface), ULIntRect::empty());
    }

    let html = "<html><body>dirty after paint</body></html>";
    // SAFETY: The byte string is readable for exactly its declared length.
    let html = unsafe { string::ulCreateStringUTF8(html.as_ptr().cast(), html.len()) };
    // SAFETY: The View and string are live; loading copies the HTML.
    unsafe {
        view::ulViewLoadHTML(view_handle, html);
        string::ulDestroyString(html);
        view::ulRender(renderer);

        let surface = view::ulViewGetSurface(view_handle);
        assert!(!view::ulViewGetNeedsPaint(view_handle));
        assert_eq!(bitmap::ulSurfaceGetDirtyRectCount(surface), 1);
        assert_eq!(bitmap::ulSurfaceGetDirtyBounds(surface), rect(0, 0, 20, 10));
        bitmap::ulSurfaceClearDirtyBounds(surface);

        // No new frame is produced without a paint request.
        view::ulRender(renderer);
        assert_eq!(bitmap::ulSurfaceGetDirtyRectCount(surface), 0);
        view::ulViewSetNeedsPaint(view_handle, true);
        view::ulRender(renderer);
        assert_eq!(bitmap::ulSurfaceGetDirtyRectCount(surface), 1);
        assert_eq!(bitmap::ulSurfaceGetDirtyBounds(surface), rect(0, 0, 20, 10));

        view::ulDestroyView(view_handle);
        view::ulDestroyRenderer(renderer);
        config::ulDestroyViewConfig(view_config);
    }
}

struct CallbackState {
    renderer: ULRenderer,
    view: ULView,
    callbacks: usize,
    destructions: usize,
}

unsafe extern "C" fn destroy_callback_state(data: *mut c_void) {
    // SAFETY: Each registration transfers this one state owner until its matching destructor.
    let state = unsafe { &mut *data.cast::<CallbackState>() };
    state.destructions += 1;
}

#[test]
fn renderer_destruction_releases_child_view_callback_data() {
    let renderer = view::ulCreateRenderer(ptr::null_mut());
    let view_config = config::ulCreateViewConfig();
    // SAFETY: The renderer and view config are live for view creation.
    let view_handle = unsafe { view::ulCreateView(renderer, 16, 12, view_config, ptr::null_mut()) };
    let state = Box::into_raw(Box::new(CallbackState {
        renderer,
        view: view_handle,
        callbacks: 0,
        destructions: 0,
    }));

    // SAFETY: The callback registration owns `state` until the View is destroyed. Destroying the
    // Renderer also destroys this child View; neither borrowed handle is used again by the test.
    unsafe {
        view::ulViewSetBeginLoadingCallback(
            view_handle,
            None,
            state.cast(),
            Some(destroy_callback_state),
        );
        view::ulDestroyRenderer(renderer);
        assert_eq!((*state).destructions, 1);
        drop(Box::from_raw(state));
        config::ulDestroyViewConfig(view_config);
    }
}

unsafe extern "C" fn request_renderer_destruction(
    data: *mut c_void,
    view_handle: ULView,
    _: u64,
    _: bool,
    _: ULString,
) {
    // SAFETY: The registration keeps this state alive until deferred View destruction finishes.
    let state = unsafe { &mut *data.cast::<CallbackState>() };
    debug_assert_eq!(view_handle, state.view);
    state.callbacks += 1;
    // SAFETY: Reentrant destruction is deferred by the active load callback. The callback does not
    // access the View, its borrowed resources, or the Renderer after requesting destruction.
    unsafe { view::ulDestroyRenderer(state.renderer) };
}

#[test]
fn renderer_destruction_from_view_callback_is_deferred_and_complete() {
    let renderer = view::ulCreateRenderer(ptr::null_mut());
    let view_config = config::ulCreateViewConfig();
    // SAFETY: The renderer and view config are live for view creation.
    let view_handle = unsafe { view::ulCreateView(renderer, 16, 12, view_config, ptr::null_mut()) };
    let state = Box::into_raw(Box::new(CallbackState {
        renderer,
        view: view_handle,
        callbacks: 0,
        destructions: 0,
    }));

    // SAFETY: The state remains allocated across callback invocation and deferred destruction.
    unsafe {
        view::ulViewSetBeginLoadingCallback(
            view_handle,
            Some(request_renderer_destruction),
            state.cast(),
            Some(destroy_callback_state),
        );
    }
    let html = "<html><body>reentrant destruction</body></html>";
    // SAFETY: The byte string is readable for exactly its declared length.
    let html = unsafe { string::ulCreateStringUTF8(html.as_ptr().cast(), html.len()) };
    // SAFETY: Loading owns no HTML borrow. The callback destroys the View and Renderer before this
    // call returns, so the test subsequently accesses only its independent state and configs.
    unsafe {
        view::ulViewLoadHTML(view_handle, html);
        string::ulDestroyString(html);
        assert_eq!((*state).callbacks, 1);
        assert_eq!((*state).destructions, 1);
        drop(Box::from_raw(state));
        config::ulDestroyViewConfig(view_config);
    }
}
