//! Hashes from Windows' own cryptography, so that no library is needed.

use windows::{
    Win32::Security::Cryptography::{
        BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_HMAC_SHA256_ALG_HANDLE, BCRYPT_MD5_ALG_HANDLE,
        BCRYPT_SHA1_ALG_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
        BCryptHashData,
    },
    core::Result,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Md5,
    Sha1,
    Sha256,
}

impl Kind {
    /// Bytes of a result.
    pub fn size(self) -> usize {
        match self {
            Self::Md5 => 16,
            Self::Sha1 => 20,
            Self::Sha256 => 32,
        }
    }

    fn algorithm(self) -> BCRYPT_ALG_HANDLE {
        match self {
            Self::Md5 => BCRYPT_MD5_ALG_HANDLE,
            Self::Sha1 => BCRYPT_SHA1_ALG_HANDLE,
            Self::Sha256 => BCRYPT_SHA256_ALG_HANDLE,
        }
    }
}

/// A hash that is fed piece by piece.
pub struct Hash {
    handle: BCRYPT_HASH_HANDLE,
    size: usize,
}

impl Hash {
    pub fn new(kind: Kind) -> Result<Self> {
        Self::open(kind.algorithm(), None, kind.size())
    }

    /// Proves that whoever made the result knows `secret`: HMAC with SHA-256.
    pub fn with_secret(secret: &[u8]) -> Result<Self> {
        Self::open(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(secret), Kind::Sha256.size())
    }

    fn open(algorithm: BCRYPT_ALG_HANDLE, secret: Option<&[u8]>, size: usize) -> Result<Self> {
        let mut handle = BCRYPT_HASH_HANDLE::default();
        // SAFETY: the algorithm is one that Windows always has open, and `drop` closes the new handle.
        unsafe { BCryptCreateHash(algorithm, &mut handle, None, secret, 0).ok()? };
        Ok(Self { handle, size })
    }

    pub fn add(&mut self, bytes: &[u8]) -> Result<()> {
        // SAFETY: the handle is open, and Windows only reads `bytes` during the call.
        unsafe { BCryptHashData(self.handle, bytes, 0).ok() }
    }

    pub fn finish(self) -> Result<Vec<u8>> {
        let mut result = vec![0; self.size];
        // SAFETY: the handle is open, and the result has the size this kind of hash writes.
        unsafe { BCryptFinishHash(self.handle, &mut result, 0).ok()? };
        Ok(result)
    }
}

impl Drop for Hash {
    fn drop(&mut self) {
        // SAFETY: the handle is open and nobody uses it after this.
        let _ = unsafe { BCryptDestroyHash(self.handle) };
    }
}

/// The hash of bytes that are all here.
pub fn hash(kind: Kind, bytes: &[u8]) -> Result<Vec<u8>> {
    let mut hash = Hash::new(kind)?;
    hash.add(bytes)?;
    hash.finish()
}

/// HMAC with SHA-256 of bytes that are all here.
pub fn sign(secret: &[u8], bytes: &[u8]) -> Result<Vec<u8>> {
    let mut hash = Hash::with_secret(secret)?;
    hash.add(bytes)?;
    hash.finish()
}

/// Such as "a9993e36".
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let digits = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    digits.map(|digit| char::from(DIGITS[usize::from(digit)])).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/security/hash.rs"]
mod tests;
