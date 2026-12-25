#![cfg(feature = "dx12")]

use core::ffi::{c_char, c_void};
use std::ffi::{CStr, CString};
use std::ptr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use neo_ultralight::gpu_driver::*;
use neo_ultralight::types::{ULBitmap, ULIntRect, ULRenderer, ULView};
use neo_ultralight::{config, string, view};

// The registered GPUDriver and deferred-destroy queue are process-global.
static TEST_DRIVER: Mutex<()> = Mutex::new(());
static EVENTS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static NEXT_TEXTURE: AtomicU32 = AtomicU32::new(1);
static NEXT_RENDER_BUFFER: AtomicU32 = AtomicU32::new(1);
static NEXT_GEOMETRY: AtomicU32 = AtomicU32::new(1);
static VIEW_KEY: AtomicUsize = AtomicUsize::new(0);
static DESTROY_AFTER: AtomicUsize = AtomicUsize::new(usize::MAX);
static DESTROY_REQUESTED: AtomicUsize = AtomicUsize::new(0);
static RENDERER_DESTROY: AtomicUsize = AtomicUsize::new(0);

fn test_driver() -> std::sync::MutexGuard<'static, ()> {
    TEST_DRIVER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn event(name: &'static str) {
    let count = {
        let mut events = EVENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        events.push(name);
        events.len()
    };
    let key = VIEW_KEY.load(Ordering::SeqCst);
    if key != 0
        && count == DESTROY_AFTER.load(Ordering::SeqCst)
        && DESTROY_REQUESTED.swap(1, Ordering::SeqCst) == 0
    {
        neoGpuDriverDestroyView(key);
    }
}

fn reset(view_key: usize, destroy_after: usize) {
    DESTROY_REQUESTED.store(1, Ordering::SeqCst);
    ulPlatformSetGPUDriver(ULGPUDriver::default());
    DESTROY_REQUESTED.store(0, Ordering::SeqCst);
    EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
    NEXT_TEXTURE.store(1, Ordering::SeqCst);
    NEXT_RENDER_BUFFER.store(1, Ordering::SeqCst);
    NEXT_GEOMETRY.store(1, Ordering::SeqCst);
    VIEW_KEY.store(view_key, Ordering::SeqCst);
    DESTROY_AFTER.store(destroy_after, Ordering::SeqCst);
}

unsafe extern "C" fn begin() {
    event("begin");
}

unsafe extern "C" fn end() {
    event("end");
}

unsafe extern "C" fn next_texture() -> u32 {
    NEXT_TEXTURE.fetch_add(1, Ordering::SeqCst)
}

unsafe extern "C" fn next_render_buffer() -> u32 {
    NEXT_RENDER_BUFFER.fetch_add(1, Ordering::SeqCst)
}

unsafe extern "C" fn next_geometry() -> u32 {
    NEXT_GEOMETRY.fetch_add(1, Ordering::SeqCst)
}

unsafe extern "C" fn create_texture(id: u32, _: ULBitmap, _: u32) {
    event(match id {
        1 => "create_texture:1",
        2 => "create_texture:2",
        _ => "create_texture:unexpected",
    });
}

unsafe extern "C" fn update_texture(_: u32, _: ULBitmap, _: ULIntRect) {
    event("update_texture");
}

unsafe extern "C" fn destroy_texture(id: u32) {
    event(match id {
        1 => "destroy_texture:1",
        2 => "destroy_texture:2",
        _ => "destroy_texture:unexpected",
    });
}

unsafe extern "C" fn create_render_buffer(_: u32, _: ULRenderBuffer) {
    event("create_render_buffer");
}

unsafe extern "C" fn destroy_render_buffer(_: u32) {
    event("destroy_render_buffer");
}

unsafe extern "C" fn create_geometry(_: u32, _: ULVertexBuffer, _: ULIndexBuffer) {
    event("create_geometry");
}

unsafe extern "C" fn update_geometry(_: u32, _: ULVertexBuffer, _: ULIndexBuffer) {
    event("update_geometry");
}

unsafe extern "C" fn destroy_geometry(_: u32) {
    event("destroy_geometry");
}

unsafe extern "C" fn commands(_: ULCommandList) {
    event("commands");
}

fn callbacks() -> ULGPUDriver {
    ULGPUDriver {
        begin_synchronize: Some(begin),
        end_synchronize: Some(end),
        next_texture_id: Some(next_texture),
        create_texture: Some(create_texture),
        update_texture: Some(update_texture),
        destroy_texture: Some(destroy_texture),
        next_render_buffer_id: Some(next_render_buffer),
        create_render_buffer: Some(create_render_buffer),
        destroy_render_buffer: Some(destroy_render_buffer),
        next_geometry_id: Some(next_geometry),
        create_geometry: Some(create_geometry),
        update_geometry: Some(update_geometry),
        destroy_geometry: Some(destroy_geometry),
        update_command_list: Some(commands),
        get_device_caps: None,
    }
}

#[test]
fn destruction_stops_each_remaining_resource_callback() {
    let _test_driver = test_driver();
    let pixels = [255u8; 16];
    let cases = [
        (1, "create_texture:1,destroy_texture:1"),
        (
            2,
            "create_texture:1,create_texture:2,destroy_texture:1,destroy_texture:2",
        ),
        (
            3,
            "create_texture:1,create_texture:2,create_render_buffer,destroy_render_buffer,destroy_texture:1,destroy_texture:2",
        ),
        (
            4,
            "create_texture:1,create_texture:2,create_render_buffer,create_geometry,destroy_geometry,destroy_render_buffer,destroy_texture:1,destroy_texture:2",
        ),
        (
            5,
            "create_texture:1,create_texture:2,create_render_buffer,create_geometry,commands,destroy_geometry,destroy_render_buffer,destroy_texture:1,destroy_texture:2",
        ),
    ];
    for (destroy_after, middle) in cases {
        reset(0x7100, destroy_after + 1); // account for BeginSynchronize
        ulPlatformSetGPUDriver(callbacks());
        assert!(render_cpu_view(0x7100 as ULView, 2, 2, &pixels, 8).is_err());
        assert_eq!(
            EVENTS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .join(","),
            format!("begin,{middle},end"),
            "destruction after event {destroy_after}"
        );
    }

    for (destroy_after, update) in [(2, false), (4, true)] {
        reset(0x7200, usize::MAX);
        ulPlatformSetGPUDriver(callbacks());
        render_cpu_view(0x7200 as ULView, 2, 2, &pixels, 8).unwrap();
        EVENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        DESTROY_AFTER.store(destroy_after, Ordering::SeqCst);
        assert!(render_cpu_view(0x7200 as ULView, 2, 2, &pixels, 8).is_err());
        let middle = if update {
            "update_texture,update_geometry,commands,destroy_geometry,destroy_render_buffer,destroy_texture:1,destroy_texture:2"
        } else {
            "update_texture,destroy_geometry,destroy_render_buffer,destroy_texture:1,destroy_texture:2"
        };
        assert_eq!(
            EVENTS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .join(","),
            format!("begin,{middle},end")
        );
    }
    reset(0, usize::MAX);
}

unsafe extern "C" fn destroy_renderer(_: u32, _: ULBitmap, _: u32) {
    event("create_texture:1");
    if RENDERER_DESTROY.swap(1, Ordering::SeqCst) == 0 {
        // SAFETY: The renderer is owned by this test and is deliberately not used afterwards.
        unsafe { view::ulDestroyRenderer(VIEW_KEY.load(Ordering::SeqCst) as ULRenderer) };
    }
}

#[test]
fn renderer_destruction_respects_deferred_view_teardown() {
    let _test_driver = test_driver();
    reset(0, usize::MAX);
    let renderer = view::ulCreateRenderer(ptr::null_mut());
    let view_config = config::ulCreateViewConfig();
    config::ulViewConfigSetIsAccelerated(view_config, true);
    assert!(!renderer.is_null());
    let view_handle = unsafe { view::ulCreateView(renderer, 2, 2, view_config, ptr::null_mut()) };
    assert!(!view_handle.is_null());
    VIEW_KEY.store(renderer as usize, Ordering::SeqCst);
    RENDERER_DESTROY.store(0, Ordering::SeqCst);
    let mut callbacks = callbacks();
    callbacks.create_texture = Some(destroy_renderer);
    ulPlatformSetGPUDriver(callbacks);

    let html = b"<html><body>callback teardown</body></html>";
    unsafe {
        let html = string::ulCreateStringUTF8(html.as_ptr().cast(), html.len());
        view::ulViewLoadHTML(view_handle, html);
        string::ulDestroyString(html);
    }
    // Renderer teardown is deferred until the active paint returns. No GPU ID
    // has been destroyed yet; final View teardown must still stay synchronized.
    unsafe { view::ulRender(renderer) };
    assert_eq!(
        EVENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .join(","),
        "begin,create_texture:1,create_texture:1,create_render_buffer,create_geometry,commands,end,begin,destroy_geometry,destroy_render_buffer,destroy_texture:1,destroy_texture:2,end"
    );
    unsafe { config::ulDestroyViewConfig(view_config) };
    reset(0, usize::MAX);
}

#[test]
fn null_zero_length_pixels_never_construct_a_slice() {
    let _test_driver = test_driver();
    reset(0, usize::MAX);
    let mut sentinel = 0 as c_char;
    for (size, expected) in [
        (0, "null handle/pixels or empty size"),
        (1, "pixel buffer is null"),
    ] {
        let mut error = &mut sentinel as *mut c_char;
        let target =
            unsafe { neoGpuDriverRenderView(0, 2, 2, ptr::null::<c_void>(), size, 8, &mut error) };
        assert!(target.is_empty);
        assert!(!error.is_null());
        let message = unsafe { CStr::from_ptr(error) }.to_str().unwrap();
        assert!(message.contains(expected), "unexpected error: {message}");
        drop(unsafe { CString::from_raw(error) });
    }
}
