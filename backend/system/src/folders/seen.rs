//! How an open item looks, so that a later look can tell whether it is still the same.

use std::{
    ffi::{OsString, c_void},
    io,
    os::windows::ffi::OsStringExt,
    path::Path,
};

use backend_core::operations::admin::{Inside, Seen};
use windows::Win32::{
    Foundation::{ERROR_HANDLE_EOF, ERROR_NO_MORE_FILES},
    Storage::FileSystem::{
        FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
        FILE_ATTRIBUTE_NOT_CONTENT_INDEXED, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_READONLY,
        FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_ATTRIBUTE_SYSTEM, FILE_BASIC_INFO, FILE_ID_BOTH_DIR_INFO, FILE_ID_INFO, FILE_INFO_BY_HANDLE_CLASS,
        FILE_STANDARD_INFO, FILE_STREAM_INFO, FileBasicInfo, FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo,
        FileIdInfo, FileStandardInfo, FileStreamInfo, GetFileInformationByHandleEx, SetFileInformationByHandle,
    },
};

use super::held::{For, Held, handle};

/// Windows allows no deeper paths, and a loop on a damaged drive must end.
const DEEPEST: usize = 1_000;
/// 64 KB, as numbers of eight bytes because Windows wants it aligned.
const BUFFER: usize = 8 * 1024;

/// One item as its folder lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: OsString,
    pub attributes: u32,
    pub size: u64,
    pub changed: u64,
}

impl Listed {
    pub fn is_folder(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0
    }

    /// A link, or anything else that Windows does not keep as a plain file. It is never followed.
    pub fn is_link(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    }

    /// Reading it would download it.
    pub fn is_online(&self) -> bool {
        let online = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN;
        self.attributes & online.0 != 0
    }
}

impl Held {
    /// Opens an item only to see how it looks. Everything inside a folder is added up when `deep`.
    pub fn look(path: &Path, deep: bool, stopped: &dyn Fn() -> bool) -> io::Result<Seen> {
        let held = Self::open(path, For::Looking)?;
        let mut seen = held.seen(false, stopped)?;
        if deep && seen.is_folder && !held.facts()?.is_link() {
            seen.inside = Self::open(path, For::Reading).and_then(|folder| folder.inside(stopped)).ok();
        }
        Ok(seen)
    }

    /// How the item looks now. Everything inside a folder is added up when `deep`.
    pub fn seen(&self, deep: bool, stopped: &dyn Fn() -> bool) -> io::Result<Seen> {
        let facts = self.facts()?;
        let is_open_folder = facts.is_folder() && !facts.is_link();
        Ok(Seen {
            path: self.real_path()?,
            id: self.id()?,
            is_folder: facts.is_folder(),
            size: facts.size,
            changed: facts.changed,
            // A part that may not be read makes the sum worthless.
            inside: (deep && is_open_folder).then(|| self.inside(stopped).ok()).flatten(),
        })
    }

    /// Everything in this folder, at any depth. An error when a part of it cannot be read.
    pub fn inside(&self, stopped: &dyn Fn() -> bool) -> io::Result<Inside> {
        let mut inside = Inside::default();
        self.add_up(&mut inside, stopped, 0)?;
        Ok(inside)
    }

    fn add_up(&self, sum: &mut Inside, stopped: &dyn Fn() -> bool, depth: usize) -> io::Result<()> {
        if depth > DEEPEST {
            return Err(io::ErrorKind::InvalidData.into());
        }
        for item in self.list()? {
            if stopped() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            sum.items += 1;
            if item.is_link() {
                sum.links += 1;
            } else if item.is_folder() {
                self.child(&item.name, For::Reading)?.add_up(sum, stopped, depth + 1)?;
            } else {
                sum.bytes += item.size;
                sum.newest = sum.newest.max(item.changed);
            }
        }
        Ok(())
    }

    /// The number of its drive and its own number there.
    pub fn id(&self) -> io::Result<[u64; 3]> {
        let id: FILE_ID_INFO = self.ask(FileIdInfo)?;
        let (low, high) = id.FileId.Identifier.split_at(8);
        let number = |half: &[u8]| half.try_into().map(u64::from_le_bytes).unwrap_or_default();
        Ok([id.VolumeSerialNumber, number(low), number(high)])
    }

    /// How many names the file has. With more than one, a change here shows in another folder too.
    pub fn names(&self) -> io::Result<u32> {
        Ok(self.ask::<FILE_STANDARD_INFO>(FileStandardInfo)?.NumberOfLinks)
    }

    /// Gives this item the dates and the plain attributes of `other`, such as hidden or read-only.
    pub fn look_like(&self, other: &Self) -> io::Result<()> {
        let plain = FILE_ATTRIBUTE_READONLY
            | FILE_ATTRIBUTE_HIDDEN
            | FILE_ATTRIBUTE_SYSTEM
            | FILE_ATTRIBUTE_ARCHIVE
            | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED;
        let mut facts: FILE_BASIC_INFO = other.ask(FileBasicInfo)?;
        // Zero would mean "leave it as it is".
        facts.FileAttributes = match facts.FileAttributes & plain.0 {
            0 => FILE_ATTRIBUTE_NORMAL.0,
            attributes => attributes,
        };
        let size = size_of::<FILE_BASIC_INFO>() as u32;
        // SAFETY: the item is open, and `facts` outlives the call and has the size we say.
        Ok(unsafe {
            SetFileInformationByHandle(handle(&self.0), FileBasicInfo, (&raw const facts).cast::<c_void>(), size)
        }?)
    }

    /// Like [`Listed`], without a name.
    pub fn facts(&self) -> io::Result<Listed> {
        let basic = self.ask::<FILE_BASIC_INFO>(FileBasicInfo)?;
        let is_folder = basic.FileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        let size = self.ask::<FILE_STANDARD_INFO>(FileStandardInfo)?.EndOfFile;
        Ok(Listed {
            name: OsString::new(),
            attributes: basic.FileAttributes,
            size: if is_folder { 0 } else { size.cast_unsigned() },
            changed: if is_folder { 0 } else { basic.LastWriteTime.cast_unsigned() },
        })
    }

    /// Everything directly in this folder.
    pub fn list(&self) -> io::Result<Vec<Listed>> {
        let mut items = Vec::new();
        let mut buffer = vec![0_u64; BUFFER];
        // An open folder remembers how far it was read, so begin again at the top.
        let mut what = FileIdBothDirectoryRestartInfo;
        while self.fill(what, &mut buffer, ERROR_NO_MORE_FILES.0)? {
            what = FileIdBothDirectoryInfo;
            for record in records(&buffer) {
                let number = |at: usize| record.get(at..).and_then(|rest| rest.first_chunk::<4>().copied());
                let long = |at: usize| record.get(at..).and_then(|rest| rest.first_chunk::<8>().copied());
                let at = std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
                let (Some(size), Some(changed), Some(attributes), Some(length)) = (
                    long(std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, EndOfFile)),
                    long(std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, LastWriteTime)),
                    number(std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileAttributes)),
                    number(std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileNameLength)),
                ) else {
                    return Err(io::ErrorKind::InvalidData.into());
                };
                let name = OsString::from_wide(&text(record, at, u32::from_ne_bytes(length)));
                if name != "." && name != ".." {
                    let (size, changed) = (u64::from_ne_bytes(size), u64::from_ne_bytes(changed));
                    items.push(Listed { name, attributes: u32::from_ne_bytes(attributes), size, changed });
                }
            }
        }
        Ok(items)
    }

    /// The names of all parts of a file besides its content, for [`Self::part`].
    pub fn parts(&self) -> io::Result<Vec<Vec<u16>>> {
        let mut buffer = vec![0_u64; BUFFER];
        if !self.fill(FileStreamInfo, &mut buffer, ERROR_HANDLE_EOF.0)? {
            return Ok(Vec::new());
        }
        let content: Vec<u16> = "::$DATA".encode_utf16().collect();
        let name = |record: &[u8]| {
            let length = record.get(4..)?.first_chunk::<4>()?;
            Some(text(record, std::mem::offset_of!(FILE_STREAM_INFO, StreamName), u32::from_ne_bytes(*length)))
        };
        Ok(records(&buffer).filter_map(name).filter(|name| !name.is_empty() && *name != content).collect())
    }

    fn ask<T: Default>(&self, what: FILE_INFO_BY_HANDLE_CLASS) -> io::Result<T> {
        let mut answer = T::default();
        let to = (&raw mut answer).cast::<c_void>();
        // SAFETY: only called with the plain structure that belongs to `what`, and Windows writes no more than its size.
        unsafe { GetFileInformationByHandleEx(handle(&self.0), what, to, size_of::<T>() as u32)? };
        Ok(answer)
    }

    /// Fills `buffer` with records. False when there are no more.
    fn fill(&self, what: FILE_INFO_BY_HANDLE_CLASS, buffer: &mut [u64], end: u32) -> io::Result<bool> {
        buffer.fill(0);
        let size = size_of_val(buffer) as u32;
        // SAFETY: Windows writes at most `size` bytes to `buffer`, which outlives the call.
        match unsafe { GetFileInformationByHandleEx(handle(&self.0), what, buffer.as_mut_ptr().cast(), size) } {
            Ok(()) => Ok(true),
            Err(error) if error.code() == windows::core::HRESULT::from_win32(end) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

/// Splits what Windows wrote. Each record begins with the distance to the next one, and the last one has zero.
fn records(buffer: &[u64]) -> impl Iterator<Item = &[u8]> {
    // SAFETY: every number is eight plain bytes, and bytes need no alignment.
    let mut rest: Option<&[u8]> =
        Some(unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast(), size_of_val(buffer)) });
    std::iter::from_fn(move || {
        let record = rest?;
        let next = u32::from_ne_bytes(*record.first_chunk()?) as usize;
        rest = (next > 0).then(|| record.get(next..)).flatten();
        Some(record)
    })
}

fn text(record: &[u8], at: usize, bytes: u32) -> Vec<u16> {
    let text = record.get(at..at.saturating_add(bytes as usize)).unwrap_or_default();
    text.as_chunks::<2>().0.iter().map(|unit| u16::from_ne_bytes(*unit)).collect()
}
