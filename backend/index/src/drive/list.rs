//! Reads one folder from the disk, without admin rights.
//!
//! The standard library asks Windows for name, size, date and attributes in one go. A walk of our own
//! with FindFirstFileExW and its large buffer was measured 10% slower on normal folders.

use std::{
    ffi::OsString,
    fs, io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
    },
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use backend_core::items::{Item, ItemKind};
use windows::{
    Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM, FILE_FLAGS_AND_ATTRIBUTES,
        FIND_FIRST_EX_FLAGS, FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, GetLongPathNameW,
        WIN32_FIND_DATAW,
    },
    core::{HSTRING, PCWSTR},
};

pub const FOLDER: u8 = 1;
pub const HIDDEN: u8 = 2;
pub const SYSTEM: u8 = 4;
pub const CLOUD_ONLY: u8 = 8;
/// A folder we show but never go into: a link to elsewhere, or one whose list must be downloaded.
pub const CLOSED: u8 = 16;

/// Set in the kind of a reparse point that stands for something elsewhere, such as a junction.
const STANDS_FOR_ANOTHER: u32 = 0x2000_0000;

/// Seconds between 1601, where Windows starts counting, and 1970.
const SECONDS_TO_1970: u64 = 11_644_473_600;

/// One file or folder as the disk describes it.
pub struct Entry {
    pub name: OsString,
    /// Bytes. Zero for folders.
    pub size: u64,
    /// Seconds since 1970, or zero when unknown.
    pub modified: u32,
    pub flags: u8,
}

/// Why a folder could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListError {
    Missing,
    Denied,
    Unreadable,
}

impl ListError {
    /// A short fixed reason for the log.
    pub fn code(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Denied => "access_denied",
            Self::Unreadable => "unreadable",
        }
    }
}

/// Everything directly inside `folder`.
pub fn list_folder(folder: &Path) -> Result<Vec<Entry>, ListError> {
    let entries = fs::read_dir(long_path(folder)).map_err(|error| reason(&error))?;
    entries.map(|entry| entry.and_then(|entry| describe(&entry)).map_err(|error| reason(&error))).collect()
}

/// One item as its folder's list describes it. The item itself is not opened. `None` when it cannot be found.
pub fn look_at(path: &Path) -> Option<Entry> {
    let mut found = WIN32_FIND_DATAW::default();
    // SAFETY: `found` is the structure this level fills, and the handle is closed right after.
    unsafe {
        let path = HSTRING::from(long_path(path).as_path());
        let into = (&raw mut found).cast();
        let search =
            FindFirstFileExW(&path, FindExInfoBasic, into, FindExSearchNameMatch, None, FIND_FIRST_EX_FLAGS(0)).ok()?;
        // The answer is already here.
        let _ = FindClose(search);
    }
    let both = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    let name = found.cFileName.split(|unit| *unit == 0).next().unwrap_or_default();
    let is_link =
        found.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && found.dwReserved0 & STANDS_FOR_ANOTHER != 0;
    Some(entry(
        OsString::from_wide(name),
        found.dwFileAttributes,
        is_link,
        both(found.nFileSizeHigh, found.nFileSizeLow),
        both(found.ftLastWriteTime.dwHighDateTime, found.ftLastWriteTime.dwLowDateTime),
    ))
}

/// The path with long names, when a program reported it with old short ones such as `PROGRA~1`.
pub fn long_names(path: &Path) -> Option<PathBuf> {
    let short: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut long = vec![0; 32_768];
    // SAFETY: the path ends with a zero, and Windows is given the real length of `long`.
    let length = unsafe { GetLongPathNameW(PCWSTR(short.as_ptr()), Some(&mut long)) } as usize;
    // Zero means that the path does not exist.
    long.get(..length).filter(|name| !name.is_empty()).map(|name| OsString::from_wide(name).into())
}

/// Builds the item that the rest of the app shows.
pub fn item(name: OsString, size: u64, modified: u32, flags: u8) -> Item {
    Item {
        name: name.into_string().unwrap_or_else(|name| name.to_string_lossy().into_owned()),
        kind: if flags & FOLDER != 0 { ItemKind::Folder } else { ItemKind::File },
        size,
        modified: (modified != 0).then(|| SystemTime::UNIX_EPOCH + Duration::from_secs(modified.into())),
        hidden: flags & HIDDEN != 0,
        system: flags & SYSTEM != 0,
        cloud_only: flags & CLOUD_ONLY != 0,
    }
}

fn describe(listed: &fs::DirEntry) -> io::Result<Entry> {
    // Both are already known from the list, so neither asks the disk again.
    let (data, kind) = (listed.metadata()?, listed.file_type()?);
    // For the standard library a junction is a link too. A cloud folder is not.
    Ok(entry(listed.file_name(), data.file_attributes(), kind.is_symlink(), data.file_size(), data.last_write_time()))
}

fn entry(name: OsString, attributes: u32, is_link: bool, size: u64, modified: u64) -> Entry {
    let has = |attribute: FILE_FLAGS_AND_ATTRIBUTES| attributes & attribute.0 != 0;
    let folder = has(FILE_ATTRIBUTE_DIRECTORY);
    let on_open = has(FILE_ATTRIBUTE_RECALL_ON_OPEN);
    let cloud = on_open || has(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_OFFLINE);
    let flag = |set: bool, flag: u8| if set { flag } else { 0 };
    Entry {
        name,
        size: if folder { 0 } else { size },
        modified: seconds(modified),
        flags: flag(folder, FOLDER)
            | flag(has(FILE_ATTRIBUTE_HIDDEN), HIDDEN)
            | flag(has(FILE_ATTRIBUTE_SYSTEM), SYSTEM)
            | flag(cloud, CLOUD_ONLY)
            | flag(folder && (is_link || on_open), CLOSED),
    }
}

/// From steps of 100 nanoseconds since 1601 to seconds since 1970.
fn seconds(time: u64) -> u32 {
    u32::try_from((time / 10_000_000).saturating_sub(SECONDS_TO_1970)).unwrap_or(u32::MAX)
}

fn reason(error: &io::Error) -> ListError {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => ListError::Missing,
        io::ErrorKind::PermissionDenied => ListError::Denied,
        _ => ListError::Unreadable,
    }
}

/// The form of a path that Windows takes as it is, however long and with a dot or space at the end.
fn long_path(path: &Path) -> PathBuf {
    // Putting the parts together again leaves only backslashes, which this form needs.
    let clean = path.components().collect::<PathBuf>().into_os_string();
    let (start, rest) = match clean.as_encoded_bytes() {
        [b'\\', b'\\', b'?', ..] => return clean.into(),
        [b'\\', b'\\', ..] => (r"\\?\UNC", 1),
        _ => (r"\\?\", 0),
    };
    let mut long = OsString::from(start);
    let units: Vec<u16> = clean.encode_wide().skip(rest).collect();
    long.push(OsString::from_wide(&units));
    long.into()
}

#[cfg(test)]
#[path = "../../tests/unit/drive/list.rs"]
mod tests;
