//! Drives that open as a folder on another drive, such as `C:\Data`, beside or instead of a letter.

use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{FindFirstVolumeW, FindNextVolumeW, FindVolumeClose, GetVolumePathNamesForVolumeNameW},
    },
    core::HSTRING,
};

use super::text;

/// All paths of one drive. More than this is not worth a second try.
const MOST: usize = 32 * 1024;

struct Volumes(HANDLE);

impl Drop for Volumes {
    fn drop(&mut self) {
        // SAFETY: closes the search once, after its last use. Nothing can be done when that fails.
        let _ = unsafe { FindVolumeClose(self.0) };
    }
}

/// The folders that are drives, each with a `\` at the end. Asks no drive, so a sleeping one stays asleep.
pub fn mounted_folders() -> Vec<PathBuf> {
    // A name such as `\\?\Volume{...}\` has 49 letters, and its closing zero.
    let mut name = [0; 64];
    // SAFETY: the binding passes the buffer with its length.
    let Ok(search) = (unsafe { FindFirstVolumeW(&mut name) }) else { return Vec::new() };
    let volumes = Volumes(search);
    let mut found = Vec::new();
    loop {
        found.extend(folders_of(&text(&name)));
        // SAFETY: the search is open until `volumes` goes, and the buffer is passed with its length.
        if unsafe { FindNextVolumeW(volumes.0, &mut name) }.is_err() {
            break;
        }
    }
    found.sort();
    found
}

fn folders_of(volume: &str) -> Vec<PathBuf> {
    let (mut paths, mut length) = (vec![0; MOST], 0);
    // SAFETY: the binding passes the buffer with its length, and the other values live until the call returns.
    let got = unsafe { GetVolumePathNamesForVolumeNameW(&HSTRING::from(volume), Some(&mut paths), &mut length) };
    if got.is_ok() { folders(&paths[..(length as usize).min(MOST)]) } else { Vec::new() }
}

/// The paths in a list of Windows, where each ends with a zero, without those that are only a letter.
fn folders(list: &[u16]) -> Vec<PathBuf> {
    let paths = list.split(|unit| *unit == 0).map(String::from_utf16_lossy);
    paths.filter(|path| path.len() > r"C:\".len()).map(PathBuf::from).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/drives/mounted.rs"]
mod tests;
