//! Hears which item another program wants to see. "Show in folder" of a browser asks Windows to open a folder and to
//! select a file in it. Windows opens the folder with our app, and then looks for the window in its list of open
//! folders, to tell it the file. So we put ourselves on that list for a moment.

use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Threading::GetCurrentProcessId,
        },
        UI::{
            Shell::{IShellWindows, IWebBrowserApp, SWC_BROWSER, ShellWindows},
            WindowsAndMessaging::{
                DispatchMessageW, EnumWindows, GWL_EXSTYLE, GetWindowLongPtrW, GetWindowThreadProcessId,
                IsWindowVisible, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
                TranslateMessage, WS_EX_TOOLWINDOW,
            },
        },
    },
    core::{BOOL, Result},
};

use super::shown_folder::{Folder, Shown};
use crate::operations::on_com_thread;

/// The caller names several files right after each other.
const QUIET: Duration = Duration::from_millis(300);
/// Nobody looks at more.
const MOST: usize = 1000;
/// How often we look whether to stop.
const STEP: Duration = Duration::from_millis(100);

/// Waits until somebody selects files in `folder`, for `limit` at most. Empty when nobody did.
///
/// The first visible window of this process stands for the folder.
pub fn wait_for_selection(folder: &Path, limit: Duration, is_stopped: &(dyn Fn() -> bool + Sync)) -> Vec<PathBuf> {
    let end = Instant::now() + limit;
    let is_over = || is_stopped() || Instant::now() > end;
    let wait = || -> Result<Vec<PathBuf>> {
        let window = loop {
            match own_window() {
                Some(window) => break window,
                None if is_over() => return Ok(Vec::new()),
                None => answer_calls(STEP),
            }
        };
        let (sender, items) = channel();
        let _listed = Listed::add(folder, window, sender)?;
        Ok(collect(&items, &is_over))
    };
    // Without it the folder is open all the same, only without a selected file.
    on_com_thread(|| wait().unwrap_or_default()).unwrap_or_default()
}

fn collect(items: &Receiver<PathBuf>, is_over: &dyn Fn() -> bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut last = Instant::now();
    while !is_over() && found.len() < MOST && (found.is_empty() || last.elapsed() < QUIET) {
        answer_calls(STEP);
        for item in items.try_iter() {
            last = Instant::now();
            found.push(item);
        }
    }
    found
}

/// Calls of other programs arrive as messages of this thread.
fn answer_calls(limit: Duration) {
    // SAFETY: the messages belong to this thread, and `message` outlives the calls.
    unsafe {
        MsgWaitForMultipleObjects(None, false, limit.as_millis() as u32, QS_ALLINPUT);
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// The window of this process that is in front of its others.
fn own_window() -> Option<HWND> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: Windows gives a window, and `found` is the variable below.
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut process));
            let is_small = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
            if process != GetCurrentProcessId() || is_small || !IsWindowVisible(window).as_bool() {
                return true.into();
            }
            *(found.0 as *mut HWND) = window;
        }
        false.into()
    }
    let mut found = HWND::default();
    // SAFETY: `found` outlives the call. It fails when `look` ends it early, which is no error here.
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut found as isize)) };
    (!found.is_invalid()).then_some(found)
}

/// Our place on Windows' list of open folders, until it is dropped.
struct Listed {
    list: IShellWindows,
    number: i32,
}

impl Listed {
    fn add(folder: &Path, window: HWND, items: Sender<PathBuf>) -> Result<Self> {
        let folder = Folder::new(folder)?;
        let place = folder.value()?;
        let shown: IWebBrowserApp = Shown { window, folder, items }.into();
        // SAFETY: plain calls with values that outlive them. Windows wants the number of the window in 32 bits.
        unsafe {
            let list: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
            let number = list.Register(&shown, window.0 as isize as i32, SWC_BROWSER)?;
            let listed = Self { list, number };
            listed.list.OnNavigate(number, &place)?;
            Ok(listed)
        }
    }
}

impl Drop for Listed {
    fn drop(&mut self) {
        // SAFETY: a plain call. When it fails, the list notices that the window is gone.
        let _ = unsafe { self.list.Revoke(self.number) };
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shell/selection.rs"]
mod tests;
