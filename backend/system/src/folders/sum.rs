//! Adds up what files and folders hold, with everything inside.

use std::{
    ffi::OsString,
    mem::offset_of,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

use windows::{
    Win32::{
        Foundation::{GetLastError, NO_ERROR, SetLastError},
        Storage::FileSystem::*,
    },
    core::HSTRING,
};

use super::{
    FolderError,
    list::{is_only_in_cloud, time_from_windows},
    path::{long_path, open_folder},
    records::{Buffer, fill, name_at, records, u32_at, u64_at},
};

/// Folders are read one after the other, so a larger buffer than for one list saves no time.
const READ_SIZE: usize = 32 * 1024;
/// The bit in a link's tag that says it stands for something in another place.
const STANDS_FOR_ANOTHER: u32 = 0x2000_0000;

/// What some items hold together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sum {
    pub files: u64,
    /// Also those inside others.
    pub folders: u64,
    /// Bytes of all files.
    pub size: u64,
    /// Bytes they take on the drive. Less for compressed files and for those that are only in the cloud.
    pub on_disk: u64,
    /// Folders and files that could not be read, so there is more than the numbers say.
    pub unread: u64,
}

/// A file that was just counted.
pub struct Found<'a> {
    pub folder: &'a Path,
    pub name: OsString,
    pub size: u64,
    /// `None` when the drive does not know.
    pub modified: Option<SystemTime>,
    /// Reading it would start a download.
    pub cloud_only: bool,
}

impl Found<'_> {
    pub fn path(&self) -> PathBuf {
        child(self.folder, self.name.clone())
    }
}

/// Adds up `items` and calls `on_more` again and again. `None` when `stopped` ended it early.
///
/// Links are counted, but what they lead to is not. Nothing is opened but folders.
pub fn sum_up(items: &[PathBuf], stopped: &dyn Fn() -> bool, on_more: &mut dyn FnMut(&Sum)) -> Option<Sum> {
    sum_up_and_see(items, stopped, &mut |sum, file| {
        if file.is_none() {
            on_more(sum);
        }
    })
}

/// Like [`sum_up`], and also gives every file inside the folders that is not hidden.
pub fn sum_up_and_see(
    items: &[PathBuf],
    stopped: &dyn Fn() -> bool,
    on_more: &mut dyn FnMut(&Sum, Option<Found>),
) -> Option<Sum> {
    let mut sum = Sum::default();
    let mut waiting = Vec::new();
    for item in items {
        if stopped() {
            return None;
        }
        match add_item(item, &mut sum) {
            Ok(true) => waiting.push(item.clone()),
            Ok(false) => {}
            // Deleted since it was selected, so there is nothing to count.
            Err(FolderError::NotFound) => {}
            Err(_) => sum.unread += 1,
        }
        on_more(&sum, None);
    }
    let mut buffer = Buffer::new(READ_SIZE);
    while let Some(folder) = waiting.pop() {
        if add_folder(&folder, &mut buffer, &mut sum, &mut waiting, stopped, on_more).is_err() {
            sum.unread += 1;
        }
        if stopped() {
            return None;
        }
        on_more(&sum, None);
    }
    Some(sum)
}

/// Counts one item itself. True for a folder to look into.
fn add_item(path: &Path, sum: &mut Sum) -> Result<bool, FolderError> {
    let name = HSTRING::from(long_path(path)?.as_path());
    let mut found = WIN32_FIND_DATAW::default();
    // SAFETY: `found` is the structure this level fills, and the handle is closed right after.
    unsafe {
        let search = FindFirstFileExW(
            &name,
            FindExInfoBasic,
            (&raw mut found).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_FLAGS(0),
        )?;
        // The answer is already here.
        let _ = FindClose(search);
    }
    let size = u64::from(found.nFileSizeHigh) << 32 | u64::from(found.nFileSizeLow);
    // Only a folder's own list knows this number, so Windows is asked for a single file.
    let on_disk = || {
        let mut high = 0;
        // SAFETY: `name` ends with a zero, and `high` is a number for Windows to fill.
        unsafe {
            SetLastError(NO_ERROR);
            let low = GetCompressedFileSizeW(&name, Some(&mut high));
            if low == INVALID_FILE_SIZE && GetLastError() != NO_ERROR {
                return size;
            }
            u64::from(high) << 32 | u64::from(low)
        }
    };
    Ok(add(found.dwFileAttributes, found.dwReserved0, size, on_disk, sum))
}

fn add_folder(
    folder: &Path,
    buffer: &mut Buffer,
    sum: &mut Sum,
    waiting: &mut Vec<PathBuf>,
    stopped: &dyn Fn() -> bool,
    on_more: &mut dyn FnMut(&Sum, Option<Found>),
) -> Result<(), FolderError> {
    let file = open_folder(folder, FILE_FLAGS_AND_ATTRIBUTES(0))?;
    let mut is_first = true;
    while !stopped() && fill(&file, buffer, is_first)? {
        is_first = false;
        for record in records(buffer.units()) {
            let length = u32_at(record, offset_of!(FILE_FULL_DIR_INFO, FileNameLength));
            let name = name_at(record, offset_of!(FILE_FULL_DIR_INFO, FileName), length);
            if name == "." || name == ".." || name.is_empty() {
                continue;
            }
            let attributes = u32_at(record, offset_of!(FILE_FULL_DIR_INFO, FileAttributes));
            // For a link this field holds its tag.
            let tag = u32_at(record, offset_of!(FILE_FULL_DIR_INFO, EaSize));
            let size = u64_at(record, offset_of!(FILE_FULL_DIR_INFO, EndOfFile));
            let on_disk = || u64_at(record, offset_of!(FILE_FULL_DIR_INFO, AllocationSize));
            if add(attributes, tag, size, on_disk, sum) {
                waiting.push(child(folder, name));
            } else if attributes & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_DIRECTORY).0 == 0 {
                let changed = u64_at(record, offset_of!(FILE_FULL_DIR_INFO, LastWriteTime));
                on_more(
                    sum,
                    Some(Found {
                        folder,
                        name,
                        size,
                        modified: time_from_windows(changed),
                        cloud_only: is_only_in_cloud(attributes),
                    }),
                );
            }
        }
    }
    Ok(())
}

/// Counts one item. True for a folder to look into.
fn add(attributes: u32, tag: u32, size: u64, on_disk: impl FnOnce() -> u64, sum: &mut Sum) -> bool {
    let has = |wanted: FILE_FLAGS_AND_ATTRIBUTES| attributes & wanted.0 != 0;
    if has(FILE_ATTRIBUTE_DIRECTORY) {
        sum.folders += 1;
        // Folders of a cloud drive are links too, but they hold their own files.
        return !(has(FILE_ATTRIBUTE_REPARSE_POINT) && tag & STANDS_FOR_ANOTHER != 0);
    }
    sum.files += 1;
    sum.size += size;
    sum.on_disk += on_disk();
    false
}

/// Not with `join`, which would take a name such as `D:` for another drive.
fn child(folder: &Path, name: OsString) -> PathBuf {
    let mut path = folder.as_os_str().to_owned();
    if !path.to_string_lossy().ends_with('\\') {
        path.push(OsString::from_wide(&[u16::from(b'\\')]));
    }
    path.push(name);
    path.into()
}

#[cfg(test)]
#[path = "../../tests/unit/folders/sum.rs"]
mod tests;
