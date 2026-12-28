//! Checksums of files. SHA-256 and MD5 come from Windows, BLAKE3 from `core`.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};

use backend_core::operations::{blake3::Blake3, checksums::HashKind};
use windows::Win32::{
    Foundation::{ERROR_SHARING_VIOLATION, HANDLE, STATUS_SUCCESS},
    Security::Cryptography::{
        BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_MD5_ALG_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash,
        BCryptDestroyHash, BCryptFinishHash, BCryptHashData,
    },
    Storage::FileSystem::{
        FILE_BASIC_INFO, FILE_ID_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ, FileBasicInfo, FileIdInfo,
        GetFileInformationByHandleEx,
    },
};

use crate::{
    folders::long_path,
    media::{MediaError, open_shared},
};

/// Large enough that reading is not the slow part, small enough to stop quickly.
const PORTION: usize = 1024 * 1024;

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
    let mut portion = vec![0; PORTION];
    loop {
        let got = match file.read(&mut portion) {
            Ok(0) => break,
            Ok(got) => got,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        hashes.iter_mut().try_for_each(|hash| hash.add(&portion[..got]))?;
        if !read(got as u64) {
            return Err(HashError::File(MediaError::Stopped));
        }
    }
    // Windows notes some changes only when the writer closes the file, so a writer alone is a reason too.
    refuse_writers(&path)?;
    // Under the same name there may be another file by now.
    if Look::of(&file)? != before || Look::of(&open_shared(&path).map_err(HashError::File)?)? != before {
        return Err(HashError::Changed);
    }
    hashes.into_iter().map(Hash::finish).collect()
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
    Windows(WindowsHash, usize),
    Blake3(Box<Blake3>),
}

impl Hash {
    fn new(kind: HashKind) -> Result<Self, HashError> {
        match kind {
            HashKind::Sha256 => Ok(Self::Windows(WindowsHash::new(BCRYPT_SHA256_ALG_HANDLE)?, 32)),
            HashKind::Md5 => Ok(Self::Windows(WindowsHash::new(BCRYPT_MD5_ALG_HANDLE)?, 16)),
            HashKind::Blake3 => Ok(Self::Blake3(Box::default())),
        }
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), HashError> {
        match self {
            Self::Windows(hash, _) => hash.add(bytes),
            Self::Blake3(hash) => {
                hash.add(bytes);
                Ok(())
            }
        }
    }

    fn finish(self) -> Result<String, HashError> {
        let bytes = match self {
            Self::Windows(hash, length) => hash.finish(length)?,
            Self::Blake3(hash) => hash.finish().to_vec(),
        };
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }
}

/// A hash that Windows is working on.
struct WindowsHash(BCRYPT_HASH_HANDLE);

impl WindowsHash {
    fn new(kind: BCRYPT_ALG_HANDLE) -> Result<Self, HashError> {
        let mut hash = BCRYPT_HASH_HANDLE::default();
        // SAFETY: Windows makes its own memory for the hash, and `Drop` frees it.
        let made = unsafe { BCryptCreateHash(kind, &mut hash, None, None, 0) };
        check(made).map(|()| Self(hash))
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), HashError> {
        // SAFETY: the hash is open, and `bytes` is only read during the call.
        check(unsafe { BCryptHashData(self.0, bytes, 0) })
    }

    fn finish(self, length: usize) -> Result<Vec<u8>, HashError> {
        let mut bytes = vec![0; length];
        // SAFETY: the hash is open, and `bytes` has the size of this kind.
        check(unsafe { BCryptFinishHash(self.0, &mut bytes, 0) }).map(|()| bytes)
    }
}

impl Drop for WindowsHash {
    fn drop(&mut self) {
        // SAFETY: made in `new` and not used again.
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}

fn check(status: windows::Win32::Foundation::NTSTATUS) -> Result<(), HashError> {
    if status == STATUS_SUCCESS { Ok(()) } else { Err(HashError::File(MediaError::Windows)) }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/hash.rs"]
mod tests;
