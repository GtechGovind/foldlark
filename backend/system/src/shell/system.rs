use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

use windows::Win32::System::SystemInformation::GetSystemDirectoryW;

/// Where Windows keeps its own programs. It comes from Windows itself, because a variable of the environment could
/// say anything.
pub fn system_folder() -> PathBuf {
    let mut path = [0; 260];
    // SAFETY: Windows writes at most the length of the buffer.
    let length = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    // The folder can always be read, and its name is always short.
    PathBuf::from(OsString::from_wide(path.get(..length).unwrap_or_default()))
}
