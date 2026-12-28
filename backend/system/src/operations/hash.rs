//! Checksums of files to show and to compare, and fingerprints that tell the app which files have the same content.
//! SHA-256 and MD5 come from Windows, BLAKE3 from `core`.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
};

use backend_core::operations::{blake3::Blake3, checksums::HashKind};
use windows::Win32::{
    Foundation::{ERROR_SHARING_VIOLATION, HANDLE},
    Storage::FileSystem::{
        FILE_BASIC_INFO, FILE_FLAG_OPEN_NO_RECALL, FILE_ID_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ, FileBasicInfo,
        FileIdInfo, GetFileInformationByHandleEx,
    },
};

use super::OperationError;
use crate::{
    folders::{is_only_in_cloud, long_path},
    media::{MediaError, open_shared},
    security::hash,
};

/// Large enough that reading is not the slow part, small enough to stop quickly.
const PORTION: usize = 1024 * 1024;
/// Read at both ends of a file for a first quick look.
const END: u64 = 64 * 1024;

/// SHA-256. Nobody has ever found two contents with the same one.
pub type Fingerprint = [u8; 32];

/// Why a file has no checksum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HashError {
    /// It was written to, or replaced, while it was read. Its checksum would be of no file at all.
    Changed,
    /// Another program has it open for writing, so it may change at any moment.
    BeingWritten,
    /// The file cannot be read.
    File(MediaError),
}

impl HashError {
    /// A short fixed reason for logs and messages.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Changed => "file_changed",
            Self::BeingWritten => "being_written",
            Self::File(error) => error.code(),
        }
    }
}

impl From<io::Error> for HashError {
    fn from(error: io::Error) -> Self {
        Self::File(error.into())
    }
}

/// The checksums of one file in small letters, in the order of `kinds`, after reading it once.
///
/// `read` hears of every portion and stops the work by returning false. A file only in the cloud is not downloaded.
pub fn hash_file(path: &Path, kinds: &[HashKind], read: &mut dyn FnMut(u64) -> bool) -> Result<Vec<String>, HashError> {
    let path = long_path(path).map_err(|_| HashError::File(MediaError::NotFound))?;
    let mut file = open_shared(&path).map_err(HashError::File)?;
    let before = Look::of(&file)?;
    let mut hashes = kinds.iter().map(|kind| Hash::new(*kind)).collect::<Result<Vec<_>, _>>()?;
    read_portions(&mut file, &mut |portion| {
        hashes.iter_mut().try_for_each(|hash| hash.add(portion))?;
        if read(portion.len() as u64) { Ok(()) } else { Err(HashError::File(MediaError::Stopped)) }
    })?;
    // Windows notes some changes only when the writer closes the file, so a writer alone is a reason too.
    refuse_writers(&path)?;
    // Under the same name there may be another file by now.
    if Look::of(&file)? != before || Look::of(&open_shared(&path).map_err(HashError::File)?)? != before {
        return Err(HashError::Changed);
    }
    hashes.into_iter().map(Hash::finish).collect()
}

/// Hands over the rest of a file, one portion after the other.
fn read_portions<E: From<io::Error>>(file: &mut File, take: &mut dyn FnMut(&[u8]) -> Result<(), E>) -> Result<(), E> {
    let mut portion = vec![0; PORTION];
    loop {
        match file.read(&mut portion) {
            Ok(0) => return Ok(()),
            Ok(got) => take(&portion[..got])?,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
}

/// Opens a file that is on this PC for reading. One that is only in the cloud is not downloaded, and fails.
pub fn open_local(path: &Path) -> Result<File, OperationError> {
    check_local(OpenOptions::new().read(true), path)
}

/// The same, and nobody can change, move or delete the file until it is closed again.
pub fn hold(path: &Path) -> Result<File, OperationError> {
    check_local(OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0), path)
}

fn check_local(how: &mut OpenOptions, path: &Path) -> Result<File, OperationError> {
    let path = long_path(path).map_err(|_| OperationError::BadName)?;
    let file = how.custom_flags(FILE_FLAG_OPEN_NO_RECALL.0).open(path)?;
    if is_only_in_cloud(file.metadata()?.file_attributes()) { Err(OperationError::CloudUnavailable) } else { Ok(file) }
}

/// Of the first and the last part of a file. Files that differ here differ. Others need [`fingerprint`].
pub fn quick_fingerprint(path: &Path) -> Result<Fingerprint, OperationError> {
    let mut file = open_local(path)?;
    let size = file.metadata()?.len();
    let mut part = Vec::new();
    file.by_ref().take(END).read_to_end(&mut part)?;
    if size > END {
        file.seek(SeekFrom::Start((size - END).max(END)))?;
        file.take(END).read_to_end(&mut part)?;
    }
    let mut hash = hash::Hash::new(hash::Kind::Sha256)?;
    hash.add(&part)?;
    to_fingerprint(hash)
}

/// Whether [`quick_fingerprint`] has read all of a file of this size.
pub fn is_quick_enough(size: u64) -> bool {
    size <= 2 * END
}

/// Of the whole file. `read` hears how many bytes were read since the last time.
pub fn fingerprint(
    path: &Path,
    stopped: &dyn Fn() -> bool,
    read: &mut dyn FnMut(u64),
) -> Result<Fingerprint, OperationError> {
    let mut hash = hash::Hash::new(hash::Kind::Sha256)?;
    read_portions(&mut open_local(path)?, &mut |portion| {
        if stopped() {
            return Err(OperationError::Cancelled);
        }
        hash.add(portion)?;
        read(portion.len() as u64);
        Ok(())
    })?;
    to_fingerprint(hash)
}

fn to_fingerprint(hash: hash::Hash) -> Result<Fingerprint, OperationError> {
    hash.finish()?.try_into().map_err(|_| OperationError::Failed)
}

/// Opening a file without letting others write fails while one of them could.
fn refuse_writers(path: &Path) -> Result<(), HashError> {
    let share = FILE_SHARE_READ | FILE_SHARE_DELETE;
    match OpenOptions::new().read(true).share_mode(share.0).open(path) {
        Err(error) if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32) => Err(HashError::BeingWritten),
        opened => opened.map(drop).map_err(Into::into),
    }
}

/// Everything that tells one state of a file from another.
#[derive(PartialEq, Eq)]
struct Look {
    volume: u64,
    id: [u8; 16],
    size: u64,
    written: i64,
    /// Also changes when a program sets the other times back.
    changed: i64,
}

impl Look {
    fn of(file: &File) -> Result<Self, HashError> {
        let (mut times, mut id) = (FILE_BASIC_INFO::default(), FILE_ID_INFO::default());
        let handle = HANDLE(file.as_raw_handle());
        // SAFETY: `file` is open, and both values are passed with their own sizes.
        unsafe {
            let size = size_of::<FILE_BASIC_INFO>() as u32;
            GetFileInformationByHandleEx(handle, FileBasicInfo, (&raw mut times).cast(), size)
                .map_err(windows_error)?;
            // Some network drives have no such number. Then the times and the size have to do.
            let size = size_of::<FILE_ID_INFO>() as u32;
            let _ = GetFileInformationByHandleEx(handle, FileIdInfo, (&raw mut id).cast(), size);
        }
        Ok(Self {
            volume: id.VolumeSerialNumber,
            id: id.FileId.Identifier,
            size: file.metadata()?.len(),
            written: times.LastWriteTime,
            changed: times.ChangeTime,
        })
    }
}

fn windows_error(error: windows::core::Error) -> HashError {
    HashError::File(error.into())
}

/// One checksum that grows while the bytes go through other hands.
pub struct Hasher(Hash);

impl Hasher {
    pub fn new(kind: HashKind) -> Result<Self, HashError> {
        Hash::new(kind).map(Self)
    }

    pub fn add(&mut self, bytes: &[u8]) -> Result<(), HashError> {
        self.0.add(bytes)
    }

    /// In small letters.
    pub fn finish(self) -> Result<String, HashError> {
        self.0.finish()
    }
}

enum Hash {
    Windows(hash::Hash),
    Blake3(Box<Blake3>),
}

impl Hash {
    fn new(kind: HashKind) -> Result<Self, HashError> {
        let windows = |kind| hash::Hash::new(kind).map(Self::Windows).map_err(windows_error);
        match kind {
            HashKind::Sha256 => windows(hash::Kind::Sha256),
            HashKind::Md5 => windows(hash::Kind::Md5),
            HashKind::Blake3 => Ok(Self::Blake3(Box::default())),
        }
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), HashError> {
        match self {
            Self::Windows(hash) => hash.add(bytes).map_err(windows_error),
            Self::Blake3(hash) => {
                hash.add(bytes);
                Ok(())
            }
        }
    }

    fn finish(self) -> Result<String, HashError> {
        Ok(match self {
            Self::Windows(hash) => hash::hex(&hash.finish().map_err(windows_error)?),
            Self::Blake3(hash) => hash::hex(&hash.finish()),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/hash.rs"]
mod tests;
