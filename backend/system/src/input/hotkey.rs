//! Keys that work in every app, and the window they bring to the front or put away.

use windows::Win32::{
    Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, HWND, LPARAM, POINT, RECT, WAIT_FAILED},
    Graphics::Gdi::{
        GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
    },
    System::Threading::GetCurrentProcessId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows::core::BOOL;

use crate::signal::{Signal, wait_any};

/// Any number does. It only has to differ from others of the same thread.
const ID: i32 = 1;

/// A key with the keys held down. `key` is the number Windows has for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub windows: bool,
    pub key: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyError {
    /// Another app holds these keys.
    Taken,
    Failed,
}

/// The number Windows has for a screen. GPUI uses the same one.
pub type Screen = u64;

/// Holds `hotkey` until `stop` is set, and calls `on_press` each time it is pressed. Sleeps in between.
///
/// Meanwhile no other app gets these keys. They are given back when this returns.
pub fn follow_hotkey(
    hotkey: Hotkey,
    stop: &Signal,
    on_ready: &mut dyn FnMut(),
    on_press: &mut dyn FnMut(),
) -> Result<(), HotkeyError> {
    let held =
        [(hotkey.ctrl, MOD_CONTROL), (hotkey.alt, MOD_ALT), (hotkey.shift, MOD_SHIFT), (hotkey.windows, MOD_WIN)];
    // Holding the keys down must not show and hide the window over and over.
    let held = held.iter().filter(|(is_held, _)| *is_held).fold(MOD_NOREPEAT, |all, (_, key)| all | *key);
    // SAFETY: no pointers are passed. Without a window, Windows tells this thread when the keys are pressed.
    unsafe { RegisterHotKey(None, ID, held, hotkey.key.into()) }.map_err(|error| {
        if error.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() {
            HotkeyError::Taken
        } else {
            HotkeyError::Failed
        }
    })?;
    on_ready();
    while wait(stop, on_press) {}
    // SAFETY: this thread registered it. When this fails, it goes with the thread.
    let _ = unsafe { UnregisterHotKey(None, ID) };
    Ok(())
}

/// Sleeps until Windows has told something. False when `stop` is set.
fn wait(stop: &Signal, on_press: &mut dyn FnMut()) -> bool {
    let handles = [stop.handle()];
    // SAFETY: the handle is open. `message` outlives each call, and only this thread's messages are taken.
    unsafe {
        let woken = MsgWaitForMultipleObjectsEx(Some(&handles), u32::MAX, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        if woken == WAIT_FAILED {
            // Never seen. Without this, a failure would be asked again and again.
            wait_any(&handles, None);
        }
        let mut message = MSG::default();
        while !stop.is_set() && PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            if message.message == WM_HOTKEY {
                on_press();
            }
        }
    }
    !stop.is_set()
}

/// What [`show_or_hide`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Summoned {
    Shown,
    Hidden,
    /// This program has no window. One should open on this screen.
    NoWindow(Screen),
}

/// Puts the windows of this program away when one of them is in front. Otherwise brings the one used last
/// to the front, on the screen in use.
///
/// Only right after a hotkey: Windows lets no other program come to the front by itself. `last` is what was in
/// front when the windows were put away. Give the same one each time, 0 at first.
pub fn show_or_hide(last: &mut isize) -> Summoned {
    // SAFETY: these calls only ask, or change windows of this program. A window that is gone makes them fail,
    // and then there is nothing left to do.
    unsafe {
        let front = GetForegroundWindow();
        let screen = screen_in_use(front);
        let ours = our_windows();
        if is_ours(front) && !ours.is_empty() {
            *last = front.0 as isize;
            for window in ours {
                let _ = ShowWindowAsync(window, SW_MINIMIZE);
            }
            return Summoned::Hidden;
        }
        // Windows lists them from front to back.
        let open = ours.iter().find(|window| !IsIconic(**window).as_bool());
        let before = ours.iter().find(|window| window.0 as isize == *last);
        let Some(&window) = open.or(before).or(ours.first()) else { return Summoned::NoWindow(screen.0 as Screen) };
        bring(window, screen);
        Summoned::Shown
    }
}

/// The screen with the window in front, or the one with the mouse when that is only the desktop.
///
/// # Safety
/// `front` may be any window, also none.
unsafe fn screen_in_use(front: HWND) -> HMONITOR {
    // SAFETY: a wrong window gives the nearest screen, and `mouse` outlives the call.
    unsafe {
        if !front.is_invalid() && front != GetShellWindow() && !IsIconic(front).as_bool() {
            return MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST);
        }
        let mut mouse = POINT::default();
        // Without a mouse it is the main screen.
        let _ = GetCursorPos(&mut mouse);
        MonitorFromPoint(mouse, MONITOR_DEFAULTTONEAREST)
    }
}

/// The main windows of this program that can be seen or are minimized, from front to back.
fn our_windows() -> Vec<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    let to = LPARAM((&raw mut windows) as isize);
    // SAFETY: `add_ours` gets `windows`, which outlives the call and is used by nobody else meanwhile.
    // It never stops the list, so there is no error to hear of.
    let _ = unsafe { EnumWindows(Some(add_ours), to) };
    windows
}

unsafe extern "system" fn add_ours(window: HWND, to: LPARAM) -> BOOL {
    // SAFETY: `to` is the list from `our_windows`. The window was just given by Windows.
    unsafe {
        let is_main = IsWindowVisible(window).as_bool()
            // Having no owner is an error here.
            && GetWindow(window, GW_OWNER).is_err()
            && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0;
        if is_main && is_ours(window) {
            (*(to.0 as *mut Vec<HWND>)).push(window);
        }
    }
    true.into()
}

fn is_ours(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: `process` outlives the call. For a window that is gone it stays 0.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        process == GetCurrentProcessId()
    }
}

/// # Safety
/// `window` must be one of this program. `screen` may be gone.
unsafe fn bring(window: HWND, screen: HMONITOR) {
    // SAFETY: as the caller promises. All rectangles outlive their calls.
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let from = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if from != screen
            && let (Some(old), Some(new)) = (room(from), room(screen))
        {
            let is_full = IsZoomed(window).as_bool();
            if is_full {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            // Twice, because on a screen with another scale the window gets another size once it is there.
            for _ in 0..2 {
                let mut now = RECT::default();
                if GetWindowRect(window, &mut now).is_err() {
                    break;
                }
                let there = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) == screen;
                let to = moved(now, if there { new } else { old }, new);
                let (width, height) = (to.right - to.left, to.bottom - to.top);
                let _ = SetWindowPos(window, None, to.left, to.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            if is_full {
                let _ = ShowWindow(window, SW_MAXIMIZE);
            }
        }
        // When Windows says no, the button in the taskbar blinks instead.
        let _ = SetForegroundWindow(window);
    }
}

/// What a screen has beside the taskbar.
fn room(screen: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: `info` has its size set and outlives the call.
    unsafe { GetMonitorInfoW(screen, &mut info) }.as_bool().then_some(info.rcWork)
}

/// `window` in the same place of another screen, as large as before when that fits.
fn moved(window: RECT, from: RECT, to: RECT) -> RECT {
    let place = |start: i32, end: i32, old: (i32, i32), new: (i32, i32)| {
        let size = (end - start).min(new.1 - new.0);
        let start = (new.0 + start - old.0).clamp(new.0, new.1 - size);
        (start, start + size)
    };
    let (left, right) = place(window.left, window.right, (from.left, from.right), (to.left, to.right));
    let (top, bottom) = place(window.top, window.bottom, (from.top, from.bottom), (to.top, to.bottom));
    RECT { left, top, right, bottom }
}

#[cfg(test)]
#[path = "../../tests/unit/input/hotkey.rs"]
mod tests;
