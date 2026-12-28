//! Opens the window of Windows in which a folder is shared with other people in the network.

use std::path::Path;

use backend_core::logs::{Job, events};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, FreeLibrary, HWND},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{HRESULT, HSTRING, PCWSTR, s, w},
};

use crate::{operations::com::on_com_thread, shell::ShellError, window::front_window};

type ShowShareFolder = unsafe extern "system" fn(HWND, PCWSTR) -> HRESULT;

/// Returns when the window is closed. Nothing is shared before the user says so there.
pub fn share_folder(folder: &Path) -> Result<(), ShellError> {
    let job = Job::start(events::FOLDER_SHARE);
    let result = if folder.is_dir() {
        on_com_thread(|| show(folder)).map_err(Into::into).flatten()
    } else {
        Err(ShellError::NotFound)
    };
    match result {
        Ok(()) => job.done(None),
        // Dropping the job logs that it was cancelled.
        Err(ShellError::Cancelled) => drop(job),
        Err(error) => job.failed(error.code()),
    }
    result
}

fn show(folder: &Path) -> Result<(), ShellError> {
    let folder = HSTRING::from(folder);
    // SAFETY: the library comes from the folder of Windows only, and stays until its function has returned. The
    // function has had this form since Windows Vista.
    unsafe {
        let library = LoadLibraryExW(w!("ntshrui.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let result = match GetProcAddress(library, s!("ShowShareFolderUI")) {
            Some(function) => {
                let function = std::mem::transmute::<unsafe extern "system" fn() -> isize, ShowShareFolder>(function);
                let ended = function(front_window().unwrap_or_default(), PCWSTR(folder.as_ptr()));
                if ended == ERROR_CANCELLED.to_hresult() { Err(ShellError::Cancelled) } else { Ok(ended.ok()?) }
            }
            None => Err(ShellError::Failed),
        };
        // Nothing can be done when that fails.
        let _ = FreeLibrary(library);
        result
    }
}

/// Whether this Windows has that window.
#[cfg(test)]
pub(super) fn has_window() -> bool {
    // SAFETY: as in `show`, and nothing is called.
    unsafe {
        let Ok(library) = LoadLibraryExW(w!("ntshrui.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return false };
        let found = GetProcAddress(library, s!("ShowShareFolderUI")).is_some();
        let _ = FreeLibrary(library);
        found
    }
}

#[cfg(test)]
#[path = "../../tests/unit/network/sharing.rs"]
mod tests;
