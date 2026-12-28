//! Plays the owner who signs updates, with a key that only one test knows.

use windows::Win32::Security::Cryptography::{
    BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCryptExportKey,
    BCryptFinalizeKeyPair, BCryptGenerateKeyPair, BCryptSignHash,
};

use super::hash::{Kind, hash, hex};

pub struct Signer(BCRYPT_KEY_HANDLE);

impl Signer {
    pub fn new() -> Self {
        let mut key = BCRYPT_KEY_HANDLE::default();
        // SAFETY: the algorithm is always open, and the key lives as long as the test program.
        unsafe {
            BCryptGenerateKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, &mut key, 256, 0).ok().unwrap();
            BCryptFinalizeKeyPair(key, 0).ok().unwrap();
        }
        Self(key)
    }

    /// As in `installer/update-key.txt`.
    pub fn public(&self) -> String {
        let (mut blob, mut size) = ([0; 72], 0);
        // SAFETY: the key is open and the blob is large enough for its kind.
        unsafe { BCryptExportKey(self.0, None, BCRYPT_ECCPUBLIC_BLOB, Some(&mut blob), &mut size, 0).ok().unwrap() };
        format!("# A key for tests\n{}\n", hex(&blob[8..]))
    }

    /// The small file of a release that says `signed`.
    pub fn sign(&self, signed: &str) -> String {
        let hash = hash(Kind::Sha256, signed.as_bytes()).unwrap();
        let (mut signature, mut size) = ([0; 64], 0);
        // SAFETY: the key is open and the signature has the size of its kind.
        unsafe {
            BCryptSignHash(self.0, None, &hash, Some(&mut signature), &mut size, BCRYPT_FLAGS(0)).ok().unwrap();
        }
        format!("{}\n{signed}", hex(&signature))
    }

    /// The small file for the setup program of `version` with this content.
    pub fn release(&self, version: &str, setup: &[u8]) -> String {
        let hash = hex(&hash(Kind::Sha256, setup).unwrap());
        self.sign(&format!("Foldlark-{version}-x64-setup.exe {} {hash}\n", setup.len()))
    }
}
