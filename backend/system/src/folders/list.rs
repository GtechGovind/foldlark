//! Lists one folder.

use super::{
    FolderError,
    far::read_far,
    path::open_folder,
    records::{Buffer, name_at, records, u32_at, u64_at},
};
use crate::network::is_far;
use crate::shell::rules::Drives;
use backend_core::{
    items::{Item, ItemKind},
    logs::{Job, events},
};
use std::{
    ffi::OsString,
    fs,
    mem::offset_of,
    os::windows::{ffi::OsStringExt, io::AsRawHandle},
    path::Path,
    time::{Duration, SystemTime},
};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE},
        Storage::FileSystem::*,
    },
    core::HSTRING,
};

/// About 300 items for each read. Measured side by side on a busy PC, 100,000 files: 76 ms, against 135 ms with 64 KB,
/// 80 ms with 16 KB and 110 ms with FindFirstFileExW.
const READ_SIZE: usize = 32 * 1024;
/// After the first read, items are sent in groups of this many, so the window redraws less often.
const BATCH: usize = 2000;

/// Seconds from 1601, where Windows starts counting, to 1970.
const WINDOWS_TO_UNIX: Duration = Duration::from_secs(11_644_473_600);

/// Sends every item of `folder` in batches, a small one first, and returns how many there were.
///
/// A folder on another PC may stop answering. While it is silent, empty batches come, so that the caller can do other
/// work. Returns `None` when `stopped` ended it early. Logs `folder.open`, so the caller must not.
pub fn list_folder(
    folder: &Path,
    stopped: &dyn Fn() -> bool,
    on_batch: &mut dyn FnMut(Vec<Item>),
) -> Result<Option<u64>, FolderError> {
    let job = Job::start(events::FOLDER_OPEN);
    let result = if is_far(folder) {
        read_far(folder, true, stopped, on_batch)
    } else {
        read(folder, &|count| job.step(".first_rows", Some(count)), stopped, on_batch)
    };
    match &result {
        Ok(Some(count)) => job.done(Some(*count)),
        Ok(None) => drop(job),
        Err(error) => job.failed(error.code()),
    }
    result
}

/// Sends every item of one of many folders. The caller logs all of them together.
///
/// Without `follows_links`, a folder that is only a link to another one counts as empty, so nobody goes in circles.
pub fn list_one_of_many(
    folder: &Path,
    follows_links: bool,
    stopped: &dyn Fn() -> bool,
    on_batch: &mut dyn FnMut(Vec<Item>),
) -> Result<(), FolderError> {
    if is_far(folder) {
        return read_far(folder, follows_links, stopped, on_batch).map(drop);
    }
    if !follows_links && is_link(folder) {
        return Ok(());
    }
    read(folder, &|_| {}, stopped, on_batch).map(drop)
}

pub(super) fn is_link(folder: &Path) -> bool {
    fs::symlink_metadata(folder).is_ok_and(|found| found.is_symlink())
}

/// `on_first` hears how many came first.
pub(super) fn read(
    folder: &Path,
    on_first: &dyn Fn(u64),
    stopped: &dyn Fn() -> bool,
    on_batch: &mut dyn FnMut(Vec<Item>),
) -> Result<Option<u64>, FolderError> {
    if Drives::closed().have(folder) {
        return Err(FolderError::AccessDenied);
    }
    let folder = open_folder(folder, FILE_FLAGS_AND_ATTRIBUTES(0))?;
    let mut buffer = Buffer::new(READ_SIZE);
    let mut batch = Vec::new();
    let mut count = 0;
    let mut first = true;
    loop {
        if stopped() {
            return Ok(None);
        }
        // SAFETY: the handle is open, and the pointer and size describe one buffer we own.
        let filled = unsafe {
            GetFileInformationByHandleEx(
                HANDLE(folder.as_raw_handle()),
                FileFullDirectoryInfo,
                buffer.pointer(),
                buffer.size(),
            )
        };
        let more = match filled {
            Ok(()) => true,
            Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => false,
            // An empty drive has no `.` entry, so its very first read finds nothing.
            Err(error) if first && error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => false,
            Err(error) => return Err(error.into()),
        };
        if more {
            let before = batch.len();
            batch.extend(records(buffer.units()).filter_map(item_from_record));
            count += (batch.len() - before) as u64;
        }
        if !batch.is_empty() && (first || !more || batch.len() >= BATCH) {
            on_batch(std::mem::take(&mut batch));
        }
        if first {
            on_first(count);
        }
        first = false;
        if !more {
            return Ok(Some(count));
        }
    }
}

fn item_from_record(record: &[u16]) -> Option<Item> {
    let length = u32_at(record, offset_of!(FILE_FULL_DIR_INFO, FileNameLength));
    let name = name_at(record, offset_of!(FILE_FULL_DIR_INFO, FileName), length);
    (name != "." && name != "..").then(|| {
        new_item(
            name,
            u32_at(record, offset_of!(FILE_FULL_DIR_INFO, FileAttributes)),
            u64_at(record, offset_of!(FILE_FULL_DIR_INFO, EndOfFile)),
            u64_at(record, offset_of!(FILE_FULL_DIR_INFO, LastWriteTime)),
        )
    })
}

/// Reads one row from its folder's list. The file itself is never opened.
///
/// `NotFound` when it does not exist.
pub(super) fn read_item(path: &Path) -> Result<Item, FolderError> {
    let mut found = WIN32_FIND_DATAW::default();
    // SAFETY: `found` is the structure this level fills, and the handle is closed right after.
    unsafe {
        let search = FindFirstFileExW(
            &HSTRING::from(path),
            FindExInfoBasic,
            (&raw mut found).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_FLAGS(0),
        )?;
        // The answer is already here. A failed close changes nothing for the user.
        let _ = FindClose(search);
    }
    let both = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    let length = found.cFileName.iter().position(|unit| *unit == 0).unwrap_or(found.cFileName.len());
    Ok(new_item(
        OsString::from_wide(&found.cFileName[..length]),
        found.dwFileAttributes,
        both(found.nFileSizeHigh, found.nFileSizeLow),
        both(found.ftLastWriteTime.dwHighDateTime, found.ftLastWriteTime.dwLowDateTime),
    ))
}

fn new_item(name: OsString, attributes: u32, size: u64, modified: u64) -> Item {
    let has = |wanted: FILE_FLAGS_AND_ATTRIBUTES| attributes & wanted.0 != 0;
    let folder = has(FILE_ATTRIBUTE_DIRECTORY);
    Item {
        name: name.into_string().unwrap_or_else(|name| name.to_string_lossy().into_owned()),
        kind: if folder { ItemKind::Folder } else { ItemKind::File },
        size: if folder { 0 } else { size },
        modified: time_from_windows(modified),
        hidden: has(FILE_ATTRIBUTE_HIDDEN),
        system: has(FILE_ATTRIBUTE_SYSTEM),
        cloud_only: has(FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS),
    }
}

/// `ticks` are tenths of a microsecond since 1601. Zero means the drive does not know the time.
fn time_from_windows(ticks: u64) -> Option<SystemTime> {
    if ticks == 0 {
        return None;
    }
    let since_1601 = Duration::from_micros(ticks / 10) + Duration::from_nanos(ticks % 10 * 100);
    SystemTime::UNIX_EPOCH.checked_sub(WINDOWS_TO_UNIX)?.checked_add(since_1601)
}

#[cfg(test)]
#[path = "../../tests/unit/folders/list.rs"]
mod tests;
