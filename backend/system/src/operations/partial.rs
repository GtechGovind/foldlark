//! One file on its way: it has a name of its own until it is complete, so a cut off copy never looks finished.
//!
//! The name says which file it comes from and how that one looked. So a later try finds what is there already, and
//! never goes on with the wrong content.

use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::{FileExt, MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        FILE_ALLOCATION_INFO, FILE_BASIC_INFO, FILE_FLAG_SEQUENTIAL_SCAN, FILE_SHARE_READ, FileAllocationInfo,
        FileBasicInfo, SetFileInformationByHandle,
    },
};

use super::{
    OperationError,
    signals::Gate,
    streams::{copy_streams, has_streams},
};

/// Read and written at a time. Larger pieces were not faster.
const PIECE: usize = 1 << 20;
/// After this many bytes the drive must really have them. A power cut costs at most one such part.
const PART: u64 = 256 << 20;
/// A file that is written all the time is given up after so many tries.
const TRIES: usize = 3;
/// Other programs may read, write and even remove the source while we read it.
pub(super) const SHARE_ALL: u32 = 7;

/// How a source looks. Another size or date means other content.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Look {
    pub size: u64,
    pub modified: Option<SystemTime>,
}

impl Look {
    pub fn of(data: &fs::Metadata) -> Self {
        Self { size: data.len(), modified: data.modified().ok() }
    }
}

/// The name of `to` until it is complete, beside it: `~`, eight letters for `to`, eight for the source, `.part`.
pub(super) fn partial_path(from: &Path, look: Look, to: &Path) -> PathBuf {
    let modified = look.modified.and_then(|date| date.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
    let mut source = Hash::new();
    source.add(from.as_os_str().encode_wide().flat_map(u16::to_le_bytes));
    source.add(look.size.to_le_bytes());
    source.add(modified.as_nanos().to_le_bytes());
    to.with_file_name(format!("~{}{:08x}.part", target_letters(to), source.short()))
}

fn target_letters(to: &Path) -> String {
    let name = to.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut target = Hash::new();
    target.add(name.bytes());
    format!("{:08x}", target.short())
}

/// FNV-1a. Unlike the one in the standard library it stays the same in every version of the app.
struct Hash(u64);

impl Hash {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: impl IntoIterator<Item = u8>) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn short(&self) -> u32 {
        (self.0 >> 32) as u32 ^ self.0 as u32
    }
}

/// Whether a name is one of [`partial_path`].
fn is_partial(name: &str) -> bool {
    let letters = name.strip_prefix('~').and_then(|name| name.strip_suffix(".part"));
    letters.is_some_and(|letters| {
        letters.len() == 16 && letters.bytes().all(|letter| matches!(letter, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// Removes what cut off copies to `to` left behind: beside it for a file, and anywhere inside for a folder.
///
/// A part that is being written right now cannot be removed, so other jobs are safe.
pub fn remove_partials(to: &Path) {
    let Ok(to) = crate::folders::long_path(to) else { return };
    let remove = |folder: &Path, wanted: &dyn Fn(&str) -> bool| -> Vec<PathBuf> {
        let mut inside = Vec::new();
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_folder {
                inside.push(entry.path());
            } else if entry.file_name().to_str().is_some_and(|name| is_partial(name) && wanted(name)) {
                // One that stays does no harm: its name says that it is not complete.
                let _ = fs::remove_file(entry.path());
            }
        }
        inside
    };
    if fs::symlink_metadata(&to).is_ok_and(|data| data.is_dir()) {
        let mut folders = vec![to];
        while let Some(folder) = folders.pop() {
            folders.extend(remove(&folder, &|_| true));
        }
    } else if let Some(folder) = to.parent() {
        let letters = target_letters(&to);
        remove(folder, &|name| name.get(1..9) == Some(letters.as_str()));
    }
}

/// Copies a large file to its partial name, going on where an earlier try stopped. Returns that name.
///
/// `moved` hears how many bytes came to the copy, or were given up when the source changed.
pub(super) fn copy_large(from: &Path, to: &Path, gate: &Gate, moved: &dyn Fn(i64)) -> Result<PathBuf, OperationError> {
    let mut last = None;
    for _ in 0..TRIES {
        let mut source =
            File::options().read(true).share_mode(SHARE_ALL).custom_flags(FILE_FLAG_SEQUENTIAL_SCAN.0).open(from)?;
        let data = source.metadata()?;
        let look = Look::of(&data);
        let partial = partial_path(from, look, to);
        if let Some(old) = last.replace(partial.clone()).filter(|old| *old != partial) {
            // It belongs to how the source looked before.
            fs::remove_file(old)?;
        }
        // Others may look at it meanwhile, but not remove it.
        let mut target = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(FILE_SHARE_READ.0)
            .open(&partial)?;
        let done = copy_content(&mut source, &mut target, look.size, gate, moved)?;
        if done == look.size && Look::of(&fs::metadata(from)?) == look {
            if has_streams(&target) {
                copy_streams(&source, &target)?;
            }
            set_dates(&target, &data)?;
            return Ok(partial);
        }
        moved(-i64::try_from(done).unwrap_or(i64::MAX));
    }
    Err(OperationError::InUse)
}

fn copy_content(
    source: &mut File,
    target: &mut File,
    size: u64,
    gate: &Gate,
    moved: &dyn Fn(i64),
) -> Result<u64, OperationError> {
    let mut at = good_until(source, target, size, gate)?;
    target.set_len(at)?;
    moved(i64::try_from(at).unwrap_or(i64::MAX));
    reserve(target, size)?;
    source.seek(SeekFrom::Start(at))?;
    target.seek(SeekFrom::Start(at))?;
    let mut piece = vec![0; PIECE];
    loop {
        if !gate.pass() {
            return Err(OperationError::Cancelled);
        }
        let length = source.read(&mut piece)?;
        if length == 0 {
            return Ok(at);
        }
        target.write_all(&piece[..length])?;
        let before = at;
        at += length as u64;
        moved(length as i64);
        if before / PART != at / PART {
            target.sync_data()?;
        }
    }
}

/// How much of the target is surely right. After a power cut the last part may hold anything, so it is compared.
fn good_until(source: &File, target: &File, size: u64, gate: &Gate) -> Result<u64, OperationError> {
    let have = target.metadata()?.len();
    if have == 0 || have > size {
        return Ok(0);
    }
    let mut at = (have - 1) / PART * PART;
    let (mut left, mut right) = (vec![0; PIECE], vec![0; PIECE]);
    while at < have {
        if !gate.pass() {
            return Err(OperationError::Cancelled);
        }
        let length = PIECE.min(usize::try_from(have - at).unwrap_or(PIECE));
        read_at(source, &mut left[..length], at)?;
        read_at(target, &mut right[..length], at)?;
        if left[..length] != right[..length] {
            break;
        }
        at += length as u64;
    }
    Ok(at)
}

fn read_at(file: &File, mut piece: &mut [u8], mut at: u64) -> io::Result<()> {
    while !piece.is_empty() {
        let length = file.seek_read(piece, at)?;
        if length == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        piece = &mut piece[length..];
        at += length as u64;
    }
    Ok(())
}

/// Takes the room for the whole file at once, so that a full drive is known now and the file lies in one piece.
fn reserve(target: &File, size: u64) -> Result<(), OperationError> {
    let room = FILE_ALLOCATION_INFO { AllocationSize: i64::try_from(size).unwrap_or(i64::MAX) };
    // SAFETY: the file is open for writing, and the size given is the one of `room`.
    let reserved = unsafe {
        SetFileInformationByHandle(
            HANDLE(target.as_raw_handle()),
            FileAllocationInfo,
            std::ptr::from_ref(&room).cast(),
            size_of_val(&room) as u32,
        )
    };
    match reserved.map_err(OperationError::from) {
        Err(reason @ (OperationError::DiskFull | OperationError::FileTooLarge)) => Err(reason),
        // Some network drives cannot do it. Then room is taken while writing.
        _ => Ok(()),
    }
}

/// The date of the last change and the attributes, as Windows copies them. The new file is created today.
pub(super) fn set_dates(target: &File, source: &fs::Metadata) -> Result<(), OperationError> {
    let info = FILE_BASIC_INFO {
        LastWriteTime: source.last_write_time().cast_signed(),
        FileAttributes: source.file_attributes(),
        // Zero leaves a date as it is.
        ..Default::default()
    };
    // SAFETY: the file is open for writing, and the size given is the one of `info`.
    unsafe {
        SetFileInformationByHandle(
            HANDLE(target.as_raw_handle()),
            FileBasicInfo,
            std::ptr::from_ref(&info).cast(),
            size_of_val(&info) as u32,
        )?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/operations/partial.rs"]
mod tests;
