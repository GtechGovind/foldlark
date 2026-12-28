//! The messages go straight to a window of our own that is never shown. Nothing reaches the desktop.

use std::{cell::RefCell, rc::Rc};

use windows::{
    Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_EX_STYLE, WM_LBUTTONDOWN, WM_MOUSEMOVE, WS_POPUP,
    },
    core::w,
};

use super::*;

/// Numbers up to 9 are fingers here, and all others pens.
fn is_low(pointer: u32) -> bool {
    pointer < 10
}

struct Window(HWND);

impl Window {
    fn new() -> Self {
        // SAFETY: a plain window without a parent, removed below.
        let made = unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, -500, 100, 50, 50, None, None, None, None)
        };
        Self(made.unwrap())
    }

    fn send(&self, message: u32, id: u32, flags: u32, (x, y): (i16, i16)) {
        let long = (x as u16 as u32 | (y as u16 as u32) << 16) as isize;
        // SAFETY: the window is ours.
        unsafe { SendMessageW(self.0, message, Some(WPARAM((id | flags << 16) as usize)), Some(LPARAM(long))) };
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the window is ours.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[test]
fn fingers_are_heard_where_they_are_and_nothing_else_is() {
    let window = Window::new();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let own = heard.clone();
    let hear = move |finger: Finger| {
        own.borrow_mut().push((finger.id, finger.does, finger.at));
        true
    };
    follow(window.0.0 as isize, Box::new(hear), is_low).unwrap();
    window.send(WM_POINTERDOWN, 1, 0, (-490, 105));
    window.send(WM_POINTERUPDATE, 1, 0, (-510, 90));
    window.send(WM_POINTERUP, 1, 0, (-470, 130));
    window.send(WM_POINTERUP, 2, POINTER_MESSAGE_FLAG_CANCELED, (-500, 100));
    window.send(WM_POINTERCAPTURECHANGED, 3, 0, (-500, 100));
    let fingers = [
        (1, Does::Touch, (10, 5)),
        (1, Does::Move, (-10, -10)),
        (1, Does::Lift, (30, 30)),
        (2, Does::Lose, (0, 0)),
        (3, Does::Lose, (0, 0)),
    ];
    assert_eq!(*heard.borrow(), fingers);
    // A pen and a mouse.
    window.send(WM_POINTERDOWN, 20, 0, (-490, 105));
    window.send(WM_LBUTTONDOWN, 1, 0, (5, 5));
    window.send(WM_MOUSEMOVE, 0, 0, (5, 5));
    assert_eq!(heard.borrow().len(), fingers.len());
    // The listener goes with the window.
    assert_eq!(Rc::strong_count(&heard), 2);
    drop(window);
    assert_eq!(Rc::strong_count(&heard), 1);
}

#[test]
fn a_window_that_is_gone_takes_no_listener_and_windows_knows_no_made_up_finger() {
    let window = Window::new();
    let gone = window.0.0 as isize;
    drop(window);
    let kept = Rc::new(());
    let own = kept.clone();
    assert!(follow_fingers(gone, move |_| Rc::strong_count(&own) > 0).is_err());
    assert_eq!(Rc::strong_count(&kept), 1);
    assert!(!is_finger(1));
}
