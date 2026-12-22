use crate::{string::string, types::*};

pub struct KeyEvent {
    pub event_type: i32,
    pub modifiers: u32,
    pub virtual_key_code: i32,
    pub native_key_code: i32,
    pub text: String,
    pub unmodified_text: String,
    pub is_keypad: bool,
    pub is_auto_repeat: bool,
    pub is_system_key: bool,
}
#[unsafe(no_mangle)]
pub extern "C" fn ulCreateKeyEvent(
    event_type: i32,
    modifiers: u32,
    virtual_key_code: i32,
    native_key_code: i32,
    text: ULString,
    unmodified_text: ULString,
    is_keypad: bool,
    is_auto_repeat: bool,
    is_system_key: bool,
) -> ULKeyEvent {
    Box::into_raw(Box::new(KeyEvent {
        event_type,
        modifiers,
        virtual_key_code,
        native_key_code,
        text: string(text),
        unmodified_text: string(unmodified_text),
        is_keypad,
        is_auto_repeat,
        is_system_key,
    }))
}
/// # Safety
/// `event` must be owned and not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyKeyEvent(event: ULKeyEvent) {
    if !event.is_null() {
        drop(unsafe { Box::from_raw(event) });
    }
}

pub struct MouseEvent {
    pub event_type: i32,
    pub x: i32,
    pub y: i32,
    pub button: i32,
}
#[unsafe(no_mangle)]
pub extern "C" fn ulCreateMouseEvent(event_type: i32, x: i32, y: i32, button: i32) -> ULMouseEvent {
    Box::into_raw(Box::new(MouseEvent {
        event_type,
        x,
        y,
        button,
    }))
}
/// # Safety
/// `event` must be owned and not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyMouseEvent(event: ULMouseEvent) {
    if !event.is_null() {
        drop(unsafe { Box::from_raw(event) });
    }
}

pub struct ScrollEvent {
    pub event_type: i32,
    pub delta_x: i32,
    pub delta_y: i32,
    pub x: i32,
    pub y: i32,
}
#[unsafe(no_mangle)]
pub extern "C" fn ulCreateScrollEvent(
    event_type: i32,
    delta_x: i32,
    delta_y: i32,
    x: i32,
    y: i32,
) -> ULScrollEvent {
    Box::into_raw(Box::new(ScrollEvent {
        event_type,
        delta_x,
        delta_y,
        x,
        y,
    }))
}
/// # Safety
/// `event` must be owned and not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ulDestroyScrollEvent(event: ULScrollEvent) {
    if !event.is_null() {
        drop(unsafe { Box::from_raw(event) });
    }
}
