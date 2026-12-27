//! Fingerprints of what is in a file, made by Windows itself. Files with the same one have the same content.

use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

use windows::Win32::{
    Foundation::NTSTATUS,
    Security::Cryptography::{
        BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
        BCryptHashData,
    },
    Storage::FileSystem::{
        FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
        FILE_FLAG_OPEN_NO_RECALL, FILE_SHARE_READ,
    },
};

use super::OperationError;
use crate::folders::long_path;

/// SHA-256. Nobody has ever found two contents with the same one.
pub type Fingerprint = [u8; 32];

/// Read at both ends of a file for a first quick look.
const END: u64 = 64 * 1024;
/// Read at once. More is not faster, and Stop would come later.
const PIECE: usize = 1 << 20;

/// Opens a file that is on this PC for reading. One that is only in the cloud is not downloaded, and fails.
pub fn open_local(path: &Path) -> Result<File, OperationError> {
    check_local(OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_NO_RECALL.0), path)
}

/// The same, and nobody can change, move or delete the file until it is closed again.
pub fn hold(path: &Path) -> Result<File, OperationError> {
    let mut how = OpenOptions::new();
    check_local(how.read(true).share_mode(FILE_SHARE_READ.0).custom_flags(FILE_FLAG_OPEN_NO_RECALL.0), path)
}

fn check_local(how: &OpenOptions, path: &Path) -> Result<File, OperationError> {
    let file = how.open(long_path(path).map_err(|_| OperationError::BadName)?)?;
    let in_cloud = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    if file.metadata()?.file_attributes() & in_cloud.0 != 0 {
        return Err(OperationError::CloudUnavailable);
    }
    Ok(file)
}

/// Of the first and the last part of a file. Files that differ here differ. Others need [`fingerprint`].
pub fn quick_fingerprint(path: &Path) -> Result<Fingerprint, OperationError> {
    let mut file = open_local(path)?;
    let size = file.metadata()?.len();
    let mut hash = Hash::new()?;
    let mut part = Vec::new();
    file.by_ref().take(END).read_to_end(&mut part)?;
    if size > END {
        file.seek(SeekFrom::Start((size - END).max(END)))?;
        file.take(END).read_to_end(&mut part)?;
    }
    hash.add(&part)?;
    hash.finish()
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
    let mut file = open_local(path)?;
    let mut hash = Hash::new()?;
    let mut piece = vec![0; PIECE];
    loop {
        if stopped() {
            return Err(OperationError::Cancelled);
        }
        match file.read(&mut piece)? {
            0 => return hash.finish(),
            length => {
                hash.add(&piece[..length])?;
                read(length as u64);
            }
        }
    }
}

struct Hash(BCRYPT_HASH_HANDLE);

impl Hash {
    fn new() -> Result<Self, OperationError> {
        let mut handle = BCRYPT_HASH_HANDLE::default();
        // SAFETY: the algorithm is one that Windows always has open, and the handle goes into our own variable.
        check(unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut handle, None, None, 0) })?;
        Ok(Self(handle))
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), OperationError> {
        // SAFETY: the handle is open until drop.
        check(unsafe { BCryptHashData(self.0, bytes, 0) })
    }

    fn finish(self) -> Result<Fingerprint, OperationError> {
        let mut made = [0; 32];
        // SAFETY: the handle is open until drop, and the buffer has the size of this kind of fingerprint.
        check(unsafe { BCryptFinishHash(self.0, &mut made, 0) })?;
        Ok(made)
    }
}

impl Drop for Hash {
    fn drop(&mut self) {
        // SAFETY: the handle came from Windows, and this is the only place that closes it.
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}

fn check(status: NTSTATUS) -> Result<(), OperationError> {
    if status.is_ok() { Ok(()) } else { Err(OperationError::Failed) }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/hash.rs"]
mod tests;
