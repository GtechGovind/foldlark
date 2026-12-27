//! Reads one folder with every fact its list has, for the index. Nothing in it is opened.

use super::{
    FolderError,
    path::open_folder,
    records::{Buffer, name_at, records, u32_at, u64_at},
};
use std::{ffi::OsString, mem::offset_of, os::windows::io::AsRawHandle, path::Path};
use windows::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, ERROR_NOT_SUPPORTED, HANDLE},
    Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAGS_AND_ATTRIBUTES, FILE_FULL_DIR_INFO, FILE_ID_BOTH_DIR_INFO,
        FileFullDirectoryInfo, FileIdBothDirectoryInfo, GetFileInformationByHandleEx,
    },
};

/// Fits the thread's part of the processor's cache, and most folders are done in one read.
const READ_SIZE: usize = 32 * 1024;

/// Set in the kind of a reparse point that stands for something elsewhere, such as a junction.
const STANDS_FOR_ANOTHER: u32 = 0x2000_0000;

/// One file or folder as the list of its folder describes it.
pub struct RawEntry {
    pub name: OsString,
    /// Of Windows, such as hidden or directory.
    pub attributes: u32,
    /// A link to something elsewhere.
    pub is_link: bool,
    /// Bytes. Folders have a number of their own here that means nothing to people.
    pub size: u64,
    /// Steps of 100 nanoseconds since 1601.
    pub modified: u64,
    /// The same number for every name of one file on a drive. Zero when the drive has none.
    pub file: u64,
}

/// Everything directly inside `folder`.
pub fn read_entries(folder: &Path) -> Result<Vec<RawEntry>, FolderError> {
    let folder = open_folder(folder, FILE_FLAGS_AND_ATTRIBUTES(0))?;
    let mut buffer = Buffer::new(READ_SIZE);
    let mut entries = Vec::new();
    let mut has_numbers = true;
    let mut first = true;
    loop {
        let what = if has_numbers { FileIdBothDirectoryInfo } else { FileFullDirectoryInfo };
        // SAFETY: the handle is open, and the pointer and size describe one buffer we own.
        let filled = unsafe {
            GetFileInformationByHandleEx(HANDLE(folder.as_raw_handle()), what, buffer.pointer(), buffer.size())
        };
        match filled {
            Ok(()) => entries.extend(records(buffer.units()).filter_map(|record| entry(record, has_numbers))),
            Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => return Ok(entries),
            // An empty drive has no `.` entry, so its very first read finds nothing.
            Err(error) if first && error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(entries),
            // Drives made by programs often know only the older question.
            Err(error)
                if first
                    && has_numbers
                    && [ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED]
                        .iter()
                        .any(|code| error.code() == code.to_hresult()) =>
            {
                has_numbers = false;
                continue;
            }
            Err(error) => return Err(error.into()),
        }
        first = false;
    }
}

/// Both kinds of records begin alike. Only one has the number of the file, and so its name comes later.
fn entry(record: &[u16], has_numbers: bool) -> Option<RawEntry> {
    let length = u32_at(record, offset_of!(FILE_FULL_DIR_INFO, FileNameLength));
    let at = if has_numbers {
        offset_of!(FILE_ID_BOTH_DIR_INFO, FileName)
    } else {
        offset_of!(FILE_FULL_DIR_INFO, FileName)
    };
    let name = name_at(record, at, length);
    if name == "." || name == ".." {
        return None;
    }
    let attributes = u32_at(record, offset_of!(FILE_FULL_DIR_INFO, FileAttributes));
    // For a reparse point, this field says which kind it is.
    let kind = u32_at(record, offset_of!(FILE_FULL_DIR_INFO, EaSize));
    let file = if has_numbers { u64_at(record, offset_of!(FILE_ID_BOTH_DIR_INFO, FileId)) } else { 0 };
    Some(RawEntry {
        name,
        attributes,
        is_link: attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && kind & STANDS_FOR_ANOTHER != 0,
        size: u64_at(record, offset_of!(FILE_FULL_DIR_INFO, EndOfFile)),
        modified: u64_at(record, offset_of!(FILE_FULL_DIR_INFO, LastWriteTime)),
        // A drive that has no number for a file says so with all bits.
        file: if file == u64::MAX { 0 } else { file },
    })
}

#[cfg(test)]
#[path = "../../tests/unit/folders/entries.rs"]
mod tests;
