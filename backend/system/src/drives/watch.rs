//! Notices when drives come and go.

use super::letters;
use crate::signal::{Signal, wait_any};
use std::{
    io,
    sync::{Mutex, MutexGuard, PoisonError},
};
use windows::{
    Win32::{
        Foundation::{HWND, WAIT_FAILED},
        UI::{
            Shell::{
                SHCNE_DRIVEADD, SHCNE_DRIVEREMOVED, SHCNRF_ShellLevel, SHChangeNotifyDeregister, SHChangeNotifyEntry,
                SHChangeNotifyRegister,
            },
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

/// A window nobody sees. Windows tells every window when a drive comes or goes.
struct HiddenWindow {
    window: HWND,
    /// Zero when the shell did not take us. Then only its news about network drives is missed.
    shell: u32,
}

/// How often [`look_again`] was called, and the windows that hear of it.
static AGAIN: Mutex<(u32, Vec<isize>)> = Mutex::new((0, Vec::new()));

fn again() -> MutexGuard<'static, (u32, Vec<isize>)> {
    AGAIN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes everybody who watches the drives list them again, because one changed in a way Windows does not tell.
pub fn look_again() {
    let mut again = again();
    again.0 = again.0.wrapping_add(1);
    for window in &again.1 {
        // SAFETY: a window is in the list only while it lives, and the message carries no pointers.
        // When its queue is full, it is awake anyway.
        let _ = unsafe { PostMessageW(Some(HWND(*window as *mut _)), WM_NULL, Default::default(), Default::default()) };
    }
}

/// Calls `on_change` once at the start and again each time a drive comes, goes or was unlocked, until `stop` is set.
///
/// List the drives on another thread, because a slow drive would delay the next notice.
/// Without a window it still calls `on_change` once, and then only waits for `stop`.
pub fn watch_drives(stop: &Signal, on_change: &mut dyn FnMut()) {
    let window = HiddenWindow::new();
    let state = || (letters(), again().0);
    let mut last = state();
    on_change();
    let Ok(window) = window else {
        wait_any(&[stop.handle()], None);
        return;
    };
    while window.wait(stop) {
        // Asking for the letters takes about a millionth of a second and touches no drive.
        let now = state();
        if now != last {
            last = now;
            on_change();
        }
    }
}

impl HiddenWindow {
    fn new() -> io::Result<Self> {
        // SAFETY: "STATIC" is a class every program has, and all other pointers are left out.
        // The window belongs to this thread, which also takes its messages and closes it.
        unsafe {
            let style = (WINDOW_EX_STYLE::default(), WINDOW_STYLE::default());
            let window = CreateWindowExW(style.0, w!("STATIC"), w!(""), style.1, 0, 0, 0, 0, None, None, None, None)?;
            let everywhere = SHChangeNotifyEntry { pidl: std::ptr::null_mut(), fRecursive: true.into() };
            let what = (SHCNE_DRIVEADD | SHCNE_DRIVEREMOVED).0 as i32;
            let shell = SHChangeNotifyRegister(window, SHCNRF_ShellLevel, what, WM_APP, 1, &raw const everywhere);
            again().1.push(window.0 as isize);
            Ok(Self { window, shell })
        }
    }

    /// Sleeps until Windows has told something. False when `stop` is set.
    fn wait(&self, stop: &Signal) -> bool {
        // SAFETY: the handle is open. `message` outlives each call, and only this thread's messages are taken.
        // News that is sent, not posted, is handled inside `PeekMessageW`.
        unsafe {
            let handles = [stop.handle()];
            let woken = MsgWaitForMultipleObjectsEx(Some(&handles), u32::MAX, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            if woken == WAIT_FAILED {
                // Never seen. Without this, a failure would be asked again and again.
                wait_any(&handles, None);
            }
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        !stop.is_set()
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        again().1.retain(|window| *window != self.window.0 as isize);
        // SAFETY: both were made by this thread and are used by nobody else.
        // When closing fails, Windows does it as this thread ends.
        unsafe {
            if self.shell != 0 {
                let _ = SHChangeNotifyDeregister(self.shell);
            }
            let _ = DestroyWindow(self.window);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/drives/watch.rs"]
mod tests;
