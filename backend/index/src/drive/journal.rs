//! What changed on a drive while nobody watched, from the list of changes that Windows keeps itself.
//!
//! Windows lets every user read this list, but without names: it has only the numbers of files and folders.
//! A folder's number is turned into a path with the user's own rights, so nothing can show up here that
//! the user may not see. No service and no administrator is needed.

use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString, c_void},
    fs::{File, OpenOptions},
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, PathBuf},
};

use backend_core::search::small_letter;
use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            ExtendedFileIdType, FILE_ATTRIBUTE_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_128, FILE_ID_DESCRIPTOR,
            FILE_ID_DESCRIPTOR_0, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
            GETFINALPATHNAMEBYHANDLE_FLAGS, GetDriveTypeW, GetFinalPathNameByHandleW, OpenFileById,
        },
        System::{
            IO::DeviceIoControl,
            Ioctl::{
                FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, READ_USN_JOURNAL_DATA_V1,
                USN_JOURNAL_DATA_V0, USN_REASON_BASIC_INFO_CHANGE, USN_REASON_DATA_EXTEND, USN_REASON_DATA_OVERWRITE,
                USN_REASON_DATA_TRUNCATION, USN_REASON_FILE_CREATE, USN_REASON_FILE_DELETE,
                USN_REASON_HARD_LINK_CHANGE, USN_REASON_RENAME_NEW_NAME, USN_REASON_RENAME_OLD_NAME,
                USN_REASON_REPARSE_POINT_CHANGE, USN_REASON_SECURITY_CHANGE,
            },
            WindowsProgramming::DRIVE_FIXED,
        },
    },
    core::HSTRING,
};

use super::changes::Folders;

/// With more changed folders than this, reading the whole drive on all threads is less work.
const MOST_FOLDERS: usize = 20_000;
/// 256 KB, as numbers of eight bytes because Windows wants it aligned.
const BUFFER: usize = 32 * 1024;
/// After one of these, what we know about the inside of a folder may be wrong.
const NEW_INSIDE: u32 =
    USN_REASON_FILE_CREATE | USN_REASON_RENAME_NEW_NAME | USN_REASON_REPARSE_POINT_CHANGE | USN_REASON_SECURITY_CHANGE;
/// These give the folder a new date, which is not in the list but shows in the folder above.
const NEW_DATE: u32 = USN_REASON_FILE_CREATE
    | USN_REASON_FILE_DELETE
    | USN_REASON_RENAME_NEW_NAME
    | USN_REASON_RENAME_OLD_NAME
    | USN_REASON_HARD_LINK_CHANGE;
/// All that can change what the index knows.
const REASONS: u32 = NEW_INSIDE
    | USN_REASON_FILE_DELETE
    | USN_REASON_RENAME_OLD_NAME
    | USN_REASON_HARD_LINK_CHANGE
    | USN_REASON_BASIC_INFO_CHANGE
    | USN_REASON_DATA_EXTEND
    | USN_REASON_DATA_OVERWRITE
    | USN_REASON_DATA_TRUNCATION;

/// A place in Windows' list of changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// Windows gives a list a new number when it is begun again.
    pub list: u64,
    pub next: i64,
}

/// One change, by the numbers of the item and of the folder it is in.
struct Record {
    item: [u8; 16],
    folder: [u8; 16],
    reason: u32,
    is_folder: bool,
}

/// The end of the list now. `None` when the drive has none, such as most USB sticks.
///
/// Drives that come and go are left out: another system may write to them without a note in the list.
pub fn position(root: &Path) -> Option<Position> {
    let Some(Component::Prefix(drive)) = root.components().next() else { return None };
    let drive = HSTRING::from(format!("{}\\", drive.as_os_str().to_string_lossy()));
    // SAFETY: the text outlives the call.
    if unsafe { GetDriveTypeW(&drive) } != DRIVE_FIXED {
        return None;
    }
    end_of_list(&open(root)?)
}

/// The folders below `root` that must be looked at again to know everything up to the returned position.
///
/// `None` when the list does not reach back to `since`, or so much changed that reading the drive is quicker.
pub fn changed_since(root: &Path, since: Position, stopped: &dyn Fn() -> bool) -> Option<(Folders, Position)> {
    let drive = open(root)?;
    let until = end_of_list(&drive)?;
    if until.list != since.list {
        return None;
    }
    let mut changed: HashMap<[u8; 16], bool> = HashMap::new();
    // A folder whose rights changed may refuse to tell its path. Its parent still can.
    let mut parents = HashMap::new();
    let mut dated = HashSet::new();
    let mut next = since.next;
    let mut buffer = vec![0_u64; BUFFER];
    while next < until.next {
        let (records, after) = read(&drive, Position { next, ..since }, &mut buffer)?;
        for record in records {
            changed.entry(record.folder).or_default();
            if record.reason & NEW_DATE != 0 {
                dated.insert(record.folder);
            }
            if record.is_folder && record.reason & NEW_INSIDE != 0 {
                changed.insert(record.item, true);
                parents.insert(record.item, record.folder);
            }
        }
        if after <= next || changed.len() > MOST_FOLDERS || stopped() {
            return None;
        }
        next = after;
    }
    let top = final_path(&drive)?;
    let mut folders = Folders::new();
    for (id, everything) in changed {
        let path = path_of(&drive, id).map(|path| (path, everything));
        // One that is gone was reported in its folder too.
        let path = path.or_else(|| Some((path_of(&drive, *parents.get(&id)?)?, true)));
        if let Some((path, everything)) = path
            && let Some(below) = below(&path, &top)
        {
            if let Some(above) = below.parent().filter(|_| dated.contains(&id)) {
                folders.entry(above.into()).or_default();
            }
            *folders.entry(below).or_default() |= everything;
        }
    }
    Some((folders, until))
}

fn open(folder: &Path) -> Option<File> {
    OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES.0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(folder).ok()
}

fn end_of_list(drive: &File) -> Option<Position> {
    let mut data = USN_JOURNAL_DATA_V0::default();
    let mut length = 0;
    // SAFETY: Windows writes at most the size of `data`, and both outlive the call.
    unsafe {
        DeviceIoControl(
            HANDLE(drive.as_raw_handle()),
            FSCTL_QUERY_USN_JOURNAL,
            None,
            0,
            Some((&raw mut data).cast()),
            size_of_val(&data) as u32,
            Some(&mut length),
            None,
        )
    }
    .ok()?;
    (length as usize >= size_of_val(&data)).then_some(Position { list: data.UsnJournalID, next: data.NextUsn })
}

/// The next records and where the ones after them begin.
fn read(drive: &File, from: Position, buffer: &mut [u64]) -> Option<(Vec<Record>, i64)> {
    let ask = READ_USN_JOURNAL_DATA_V1 {
        StartUsn: from.next,
        ReasonMask: REASONS,
        UsnJournalID: from.list,
        // The kind with long numbers, which every file system has that keeps such a list.
        MinMajorVersion: 3,
        MaxMajorVersion: 3,
        ..Default::default()
    };
    let mut length = 0;
    // SAFETY: Windows reads `ask` and writes at most the size of `buffer`, and all of it outlives the call.
    unsafe {
        DeviceIoControl(
            HANDLE(drive.as_raw_handle()),
            FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
            Some((&raw const ask).cast::<c_void>()),
            size_of_val(&ask) as u32,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(buffer) as u32,
            Some(&mut length),
            None,
        )
    }
    // Also when Windows has thrown away what is so old.
    .ok()?;
    let bytes: Vec<u8> = buffer.iter().flat_map(|part| part.to_ne_bytes()).take(length as usize).collect();
    let (next, records) = bytes.split_first_chunk()?;
    Some((unpack(records)?, i64::from_ne_bytes(*next)))
}

/// `None` when a record makes no sense, because one after it could be missed.
fn unpack(mut rest: &[u8]) -> Option<Vec<Record>> {
    let mut records = Vec::new();
    while !rest.is_empty() {
        let number = |at: usize| Some(u32::from_ne_bytes(*rest.get(at..)?.first_chunk()?));
        let id = |at: usize| Some(*rest.get(at..)?.first_chunk::<16>()?);
        records.push(Record {
            item: id(8)?,
            folder: id(24)?,
            reason: number(56)?,
            is_folder: number(68)? & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
        });
        rest = rest.get(number(0).filter(|length| *length > 0)? as usize..)?;
    }
    Some(records)
}

/// Where the folder with this number is now. `None` when it is gone or not for this user.
fn path_of(drive: &File, id: [u8; 16]) -> Option<PathBuf> {
    let id = FILE_ID_DESCRIPTOR {
        dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
        Type: ExtendedFileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 { ExtendedFileId: FILE_ID_128 { Identifier: id } },
    };
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    // SAFETY: the drive is open, `id` outlives the call, and nobody else owns the new handle.
    let folder = unsafe {
        let drive = HANDLE(drive.as_raw_handle());
        let folder = OpenFileById(drive, &id, FILE_READ_ATTRIBUTES.0, share, None, FILE_FLAG_BACKUP_SEMANTICS).ok()?;
        File::from_raw_handle(folder.0)
    };
    final_path(&folder)
}

fn final_path(folder: &File) -> Option<PathBuf> {
    let mut path = vec![0; 32_768];
    // SAFETY: the folder is open, and Windows is given the real length of `path`.
    let length = unsafe {
        GetFinalPathNameByHandleW(HANDLE(folder.as_raw_handle()), &mut path, GETFINALPATHNAMEBYHANDLE_FLAGS(0))
    };
    path.get(..length as usize).filter(|path| !path.is_empty()).map(|path| OsString::from_wide(path).into())
}

/// The part of `path` below `top`, or `None` when it is somewhere else.
fn below(path: &Path, top: &Path) -> Option<PathBuf> {
    let small = |name: &OsStr| -> String { name.to_string_lossy().chars().map(small_letter).collect() };
    let mut names = path.iter();
    top.iter().all(|name| names.next().is_some_and(|other| small(other) == small(name))).then(|| names.collect())
}

#[cfg(test)]
#[path = "../../tests/unit/drive/journal.rs"]
mod tests;
