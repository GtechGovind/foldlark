//! The windows that add-ons open: an owner for them, and waiting until they are closed.

use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, WAIT_FAILED},
        System::Threading::GetCurrentProcessId,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, EnumWindows, GetCursorPos, GetWindowThreadProcessId,
            IsWindowVisible, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
            QS_ALLINPUT, TranslateMessage, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
    core::{BOOL, w},
};

use crate::threads;

/// A window often opens a moment after the call that asked for it.
const OPENS_WITHIN: Duration = Duration::from_millis(1500);
const LOOK: u32 = 200;

/// An invisible window at the pointer. What add-ons open belongs to it and appears there.
pub struct Owner(pub HWND);

impl Owner {
    pub fn new() -> Result<Self, &'static str> {
        let mut at = POINT::default();
        // SAFETY: `at` outlives the call, and the class is one that Windows always has.
        // Without the pointer's place the window is in the corner.
        unsafe {
            let _ = GetCursorPos(&mut at);
            let class = w!("STATIC");
            CreateWindowExW(WS_EX_TOOLWINDOW, class, None, WS_POPUP, at.x, at.y, 0, 0, None, None, None, None)
        }
        .map(Self)
        .map_err(|_| "no_window")
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: made by this thread, and nobody uses it any more.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Keeps the windows of this thread working until no add-on shows one or works in the background.
pub fn wait_until_closed() {
    let started = Instant::now();
    while started.elapsed() < OPENS_WITHIN || threads::others_are_working() || has_visible_window() {
        if !answer_next(LOOK) {
            return;
        }
    }
}

/// Handles messages for this long, each as soon as it comes. Other programs wait for the answers.
pub fn answer_for(time: Duration) {
    let until = Instant::now() + time;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || !answer_next(left.as_millis() as u32 + 1) {
            return;
        }
    }
}

/// Waits at most so many milliseconds for messages and handles them. `false` when waiting is not possible.
fn answer_next(most: u32) -> bool {
    // SAFETY: no handles, so it only waits for a message or the time.
    let woken = unsafe { MsgWaitForMultipleObjectsEx(None, most, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    answer_messages();
    woken != WAIT_FAILED
}

/// Handles what waits for this thread's windows.
pub fn answer_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` outlives the calls, and only messages of this thread are taken.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            // False only means that there was nothing to translate.
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn has_visible_window() -> bool {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: `found` is the `bool` from below, which outlives the enumeration.
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut process));
            if process == GetCurrentProcessId() && IsWindowVisible(window).as_bool() {
                *(found.0 as *mut bool) = true;
                return false.into();
            }
        }
        true.into()
    }
    let mut found = false;
    // SAFETY: `found` outlives the call. It reports an error when we stop early, which is fine.
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut found as isize)) };
    found
}
