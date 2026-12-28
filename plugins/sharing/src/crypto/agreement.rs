//! Two devices find a common secret that nobody who listens can know (ECDH on the curve P-256).

use windows::Win32::Security::Cryptography::{
    BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDH_P256_ALG_HANDLE, BCRYPT_ECDH_PUBLIC_P256_MAGIC, BCRYPT_KDF_RAW_SECRET,
    BCRYPT_KEY_HANDLE, BCRYPT_SECRET_HANDLE, BCryptDeriveKey, BCryptDestroySecret, BCryptExportKey,
    BCryptFinalizeKeyPair, BCryptGenerateKeyPair, BCryptImportKeyPair, BCryptSecretAgreement,
};

use super::{Key, done};
use crate::files::Code;

/// A point on the curve: x, then y.
pub type Point = [u8; 64];
/// Windows puts two numbers of four bytes before the point.
const HEAD: usize = 8;

/// Used for one connection only.
pub struct KeyPair {
    key: Key,
    pub public: Point,
}

struct Secret(BCRYPT_SECRET_HANDLE);

impl Drop for Secret {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and nobody uses it after this.
        let _ = unsafe { BCryptDestroySecret(self.0) };
    }
}

impl KeyPair {
    pub fn new() -> Result<Self, Code> {
        let mut key = BCRYPT_KEY_HANDLE::default();
        // SAFETY: `key` lives during the calls and is finished before anything else uses it.
        let key = unsafe {
            done(BCryptGenerateKeyPair(BCRYPT_ECDH_P256_ALG_HANDLE, &mut key, 256, 0))?;
            let key = Key(key);
            done(BCryptFinalizeKeyPair(key.0, 0))?;
            key
        };
        Self::of(key)
    }

    fn of(key: Key) -> Result<Self, Code> {
        let (mut blob, mut size) = ([0; HEAD + 64], 0);
        // SAFETY: the key is valid and Windows writes only into `blob`.
        done(unsafe { BCryptExportKey(key.0, None, BCRYPT_ECCPUBLIC_BLOB, Some(&mut blob), &mut size, 0) })?;
        let mut public = [0; 64];
        public.copy_from_slice(&blob[HEAD..]);
        Ok(Self { key, public })
    }

    /// The x of the common point. Fails for a point that is not on the curve.
    pub fn agree(&self, other: &Point) -> Result<[u8; 32], Code> {
        let blob = [&BCRYPT_ECDH_PUBLIC_P256_MAGIC.to_le_bytes(), &32_u32.to_le_bytes(), &other[..]].concat();
        let mut other = BCRYPT_KEY_HANDLE::default();
        let mut secret = BCRYPT_SECRET_HANDLE::default();
        let (mut x, mut size) = ([0; 32], 0);
        // SAFETY: all handles are valid while they are used, and Windows writes only into `x`.
        unsafe {
            let way = BCRYPT_ECDH_P256_ALG_HANDLE;
            done(BCryptImportKeyPair(way, None, BCRYPT_ECCPUBLIC_BLOB, &mut other, &blob, 0))?;
            let other = Key(other);
            done(BCryptSecretAgreement(self.key.0, other.0, &mut secret, 0))?;
            let secret = Secret(secret);
            done(BCryptDeriveKey(secret.0, BCRYPT_KDF_RAW_SECRET, None, Some(&mut x), &mut size, 0))?;
        }
        // Windows gives the lowest byte first.
        x.reverse();
        Ok(x)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/crypto/agreement.rs"]
mod tests;
