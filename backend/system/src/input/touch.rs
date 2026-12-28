//! Fingers on a touch screen. The window library only hears what Windows makes of them for programs that know no
//! touch: a mouse. Here the messages of the fingers are taken before Windows does that. A pen, a mouse and a
//! touchpad are left alone.

use std::io;

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        Input::Pointer::GetPointerType,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            POINTER_INPUT_TYPE, POINTER_MESSAGE_FLAG_CANCELED, PT_TOUCH, WM_NCDESTROY, WM_POINTERCAPTURECHANGED,
            WM_POINTERDOWN, WM_POINTERUP, WM_POINTERUPDATE,
        },
    },
};

/// Tells our handler from others of the same window.
const OURS: usize = 0x70C4;

/// What one finger does, at a point of the window in the pixels of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finger {
    /// The same as long as it touches. Windows uses it again later.
    pub id: u32,
    pub does: Does,
    pub at: (i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Touch,
    Move,
    Lift,
    /// Windows took it away, for a gesture of its own or because the palm lies on the screen.
    Lose,
}

struct Listener {
    heard: Box<dyn Fn(Finger) -> bool>,
    is_finger: fn(u32) -> bool,
}

/// Gives every finger in the window to `heard`, on the thread of the window, until the window is gone. What `heard`
/// answers with `false` goes to Windows as before. Call it on the thread of the window.
pub fn follow_fingers(window: isize, heard: impl Fn(Finger) -> bool + 'static) -> io::Result<()> {
    follow(window, Box::new(heard), is_finger)
}

fn follow(window: isize, heard: Box<dyn Fn(Finger) -> bool>, is_finger: fn(u32) -> bool) -> io::Result<()> {
    let listener = Box::into_raw(Box::new(Listener { heard, is_finger }));
    // SAFETY: the handler has the form that Windows wants, and takes the listener back with the window.
    if unsafe { SetWindowSubclass(HWND(window as _), Some(hear), OURS, listener as usize) }.as_bool() {
        return Ok(());
    }
    // SAFETY: Windows did not take it, so it is still ours alone.
    drop(unsafe { Box::from_raw(listener) });
    Err(io::Error::other("the window takes no listener"))
}

fn is_finger(pointer: u32) -> bool {
    let mut kind = POINTER_INPUT_TYPE::default();
    // SAFETY: `kind` lives through the call.
    unsafe { GetPointerType(pointer, &raw mut kind) }.is_ok() && kind == PT_TOUCH
}

unsafe extern "system" fn hear(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
    _: usize,
    listener: usize,
) -> LRESULT {
    let listener = listener as *mut Listener;
    if message == WM_NCDESTROY {
        // SAFETY: the last message of a window. After it nobody uses the listener any more.
        unsafe {
            let _ = RemoveWindowSubclass(window, Some(hear), OURS);
            drop(Box::from_raw(listener));
        }
    // SAFETY: it lives until the message above.
    } else if let Some(finger) = finger_of(window, message, wide, long, unsafe { &*listener }.is_finger)
        && (unsafe { &*listener }.heard)(finger)
    {
        return LRESULT(0);
    }
    // SAFETY: the same message goes on, as it came.
    unsafe { DefSubclassProc(window, message, wide, long) }
}

fn finger_of(window: HWND, message: u32, wide: WPARAM, long: LPARAM, is_finger: fn(u32) -> bool) -> Option<Finger> {
    let does = match message {
        WM_POINTERDOWN => Does::Touch,
        WM_POINTERUPDATE => Does::Move,
        WM_POINTERUP if (wide.0 >> 16) as u32 & POINTER_MESSAGE_FLAG_CANCELED != 0 => Does::Lose,
        WM_POINTERUP => Does::Lift,
        WM_POINTERCAPTURECHANGED => Does::Lose,
        _ => return None,
    };
    let id = (wide.0 & 0xFFFF) as u32;
    if !is_finger(id) {
        return None;
    }
    // Two signed halves, because a screen can lie left of the main one or above it.
    let mut at = POINT { x: i32::from(long.0 as u16 as i16), y: i32::from((long.0 >> 16) as u16 as i16) };
    // SAFETY: `at` lives through the call.
    let _ = unsafe { ScreenToClient(window, &raw mut at) };
    Some(Finger { id, does, at: (at.x, at.y) })
}

#[cfg(test)]
#[path = "../../tests/unit/input/touch.rs"]
mod tests;
