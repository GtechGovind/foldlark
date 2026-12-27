//! The SHA-256 checksum of a file: two files with the same one have the same content.

use std::{io::Read, path::Path};

use windows::Win32::Security::Cryptography::{
    BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData,
};

use super::OperationError;
use crate::media::{MediaError, open_shared};

/// Read at once. Larger parts are not faster.
const PART: usize = 256 << 10;

/// Works out the checksum, as 64 letters and digits. A file that is only in the cloud is not downloaded for it.
pub fn checksum(path: &Path, stopped: &dyn Fn() -> bool) -> Result<String, OperationError> {
    let mut file = open_shared(path).map_err(|error| match error {
        MediaError::NotFound => OperationError::NotFound,
        MediaError::AccessDenied => OperationError::AccessDenied,
        MediaError::InUse => OperationError::InUse,
        MediaError::CloudOnly => OperationError::CloudUnavailable,
        _ => OperationError::Failed,
    })?;
    let mut hash = Hash::new()?;
    let mut part = vec![0; PART];
    loop {
        if stopped() {
            return Err(OperationError::Cancelled);
        }
        match file.read(&mut part)? {
            0 => return hash.finish(),
            length => hash.add(&part[..length])?,
        }
    }
}

struct Hash(BCRYPT_HASH_HANDLE);

impl Hash {
    fn new() -> Result<Self, OperationError> {
        let mut hash = BCRYPT_HASH_HANDLE::default();
        // SAFETY: `hash` is valid for the call and closed once in `drop`. The algorithm is a fixed one of Windows.
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut hash, None, None, 0) }.ok()?;
        Ok(Self(hash))
    }

    fn add(&mut self, part: &[u8]) -> Result<(), OperationError> {
        // SAFETY: the hash is open, and `part` lives through the call.
        Ok(unsafe { BCryptHashData(self.0, part, 0) }.ok()?)
    }

    fn finish(self) -> Result<String, OperationError> {
        let mut sum = [0; 32];
        // SAFETY: the hash is open, and SHA-256 has exactly 32 bytes.
        unsafe { BCryptFinishHash(self.0, &mut sum, 0) }.ok()?;
        Ok(sum.iter().map(|byte| format!("{byte:02x}")).collect())
    }
}

impl Drop for Hash {
    fn drop(&mut self) {
        // SAFETY: opened by us and closed once.
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/hash.rs"]
mod tests;
