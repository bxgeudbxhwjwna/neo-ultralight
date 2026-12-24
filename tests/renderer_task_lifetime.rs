use neo_ultralight::types::ULRenderer;
use neo_ultralight::{config, view};

struct State {
    renderer: ULRenderer,
    destructions: usize,
}

unsafe extern "C" fn task(_: *mut std::ffi::c_void) {}

unsafe extern "C" fn destroy_and_repost(data: *mut std::ffi::c_void) {
    // SAFETY: the test owns State until the Renderer has been destroyed.
    let state = unsafe { &mut *data.cast::<State>() };
    state.destructions += 1;
    if state.destructions == 1 {
        // SAFETY: Renderer destruction has drained the queue before invoking
        // this destructor, so posting here must not deadlock or leak the task.
        unsafe {
            view::ulRendererPostTask(
                state.renderer,
                Some(task),
                data.cast(),
                Some(destroy_and_repost),
            )
        };
    }
}

#[test]
fn abandoned_task_destructor_can_post_another_task() {
    let config = unsafe { config::ulCreateConfig() };
    let renderer = unsafe { view::ulCreateRenderer(config) };
    assert!(!renderer.is_null());
    let state = Box::into_raw(Box::new(State {
        renderer,
        destructions: 0,
    }));
    unsafe {
        view::ulRendererPostTask(renderer, Some(task), state.cast(), Some(destroy_and_repost));
        view::ulDestroyRenderer(renderer);
        config::ulDestroyConfig(config);
        assert_eq!((*state).destructions, 2);
        drop(Box::from_raw(state));
    }
}
