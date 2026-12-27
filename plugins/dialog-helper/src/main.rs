//! Adds recent folders to the Open and Save windows of other programs, without any code inside those programs.

#![windows_subsystem = "windows"]

mod bar;
mod dialog;
mod watch;

use std::{
    io,
    path::PathBuf,
    sync::{Condvar, Mutex, PoisonError},
    time::Duration,
};

use plugin_api::{
    dialogs::{DialogQuestion, MOST_FOLDERS},
    serve,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

/// What the list shows. `None` until the app sent it the first time.
static FOLDERS: Mutex<Option<Vec<PathBuf>>> = Mutex::new(None);
static FOLDERS_CAME: Condvar = Condvar::new();
/// Somebody who presses the button at once waits no longer than this for the list.
const LIST_LIMIT: Duration = Duration::from_secs(1);

fn folders() -> Vec<PathBuf> {
    let folders = FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    let came = FOLDERS_CAME.wait_timeout_while(folders, LIST_LIMIT, |folders| folders.is_none());
    came.unwrap_or_else(PoisonError::into_inner).0.clone().unwrap_or_default()
}

fn main() -> io::Result<()> {
    // SAFETY: this program has no window yet. An error only means that the button looks blurred on some screens.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    serve("dialog-helper", |question, reply| match question {
        DialogQuestion::Watch(words) => watch::run(&words, reply).map_err(|_| "no_windows"),
        DialogQuestion::Folders(mut folders) => {
            folders.truncate(MOST_FOLDERS);
            *FOLDERS.lock().unwrap_or_else(PoisonError::into_inner) = Some(folders);
            FOLDERS_CAME.notify_all();
            Ok(())
        }
    })
}
