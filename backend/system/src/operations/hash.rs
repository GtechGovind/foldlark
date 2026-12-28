//! Fingerprints of what is in a file. Files with the same one have the same content.

use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    os::windows::fs::OpenOptionsExt,
    path::Path,
};

use windows::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_NO_RECALL, FILE_SHARE_READ};

use super::OperationError;
use crate::{
    folders::long_path,
    media::is_only_in_cloud,
    security::hash::{Hash, Kind, hex},
};

/// SHA-256. Nobody has ever found two contents with the same one.
pub type Fingerprint = [u8; 32];

/// Read at both ends of a file for a first quick look.
const END: u64 = 64 * 1024;
/// Read at once. More is not faster, and Stop would come later.
const PIECE: usize = 256 * 1024;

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
    if is_only_in_cloud(&file.metadata()?) { Err(OperationError::CloudUnavailable) } else { Ok(file) }
}

/// Of the first and the last part of a file. Files that differ here differ. Others need [`fingerprint`].
pub fn quick_fingerprint(path: &Path) -> Result<Fingerprint, OperationError> {
    let mut file = open_local(path)?;
    let size = file.metadata()?.len();
    let mut hash = Hash::new(Kind::Sha256)?;
    let mut part = Vec::new();
    file.by_ref().take(END).read_to_end(&mut part)?;
    if size > END {
        file.seek(SeekFrom::Start((size - END).max(END)))?;
        file.take(END).read_to_end(&mut part)?;
    }
    hash.add(&part)?;
    finish(hash)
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
    let mut hash = Hash::new(Kind::Sha256)?;
    let mut piece = vec![0; PIECE];
    loop {
        if stopped() {
            return Err(OperationError::Cancelled);
        }
        match file.read(&mut piece)? {
            0 => return finish(hash),
            length => {
                hash.add(&piece[..length])?;
                read(length as u64);
            }
        }
    }
}

/// The fingerprint of a whole file as people know it, with 64 letters and digits.
pub fn checksum(path: &Path, stopped: &dyn Fn() -> bool) -> Result<String, OperationError> {
    fingerprint(path, stopped, &mut |_| {}).map(|print| hex(&print))
}

fn finish(hash: Hash) -> Result<Fingerprint, OperationError> {
    hash.finish()?.try_into().map_err(|_| OperationError::Failed)
}

#[cfg(test)]
#[path = "../../tests/unit/operations/hash.rs"]
mod tests;
