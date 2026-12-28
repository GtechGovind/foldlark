//! What the small SSH server needs of cryptography, from Windows.

use windows::Win32::Security::Cryptography::*;

pub fn random(size: usize) -> Vec<u8> {
    let mut bytes = vec![0; size];
    // SAFETY: Windows fills the buffer.
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().unwrap() };
    bytes
}

/// A pair of keys on the curve P-256. It ends with the tests.
pub struct Pair {
    key: BCRYPT_KEY_HANDLE,
    is_agreement: bool,
}

// SAFETY: Windows lets every thread use keys.
unsafe impl Send for Pair {}
// SAFETY: as above.
unsafe impl Sync for Pair {}

impl Pair {
    pub fn new(is_agreement: bool) -> Self {
        let algorithm = if is_agreement { BCRYPT_ECDH_P256_ALG_HANDLE } else { BCRYPT_ECDSA_P256_ALG_HANDLE };
        let mut key = BCRYPT_KEY_HANDLE::default();
        // SAFETY: the handle is new and gets its keys here.
        unsafe {
            BCryptGenerateKeyPair(algorithm, &mut key, 256, 0).ok().unwrap();
            BCryptFinalizeKeyPair(key, 0).ok().unwrap();
        }
        Self { key, is_agreement }
    }

    /// The point as SSH writes it: a 4, then both numbers.
    pub fn public(&self) -> Vec<u8> {
        let (mut blob, mut size) = ([0; 72], 0);
        // SAFETY: the buffer has the size of such a key.
        unsafe { BCryptExportKey(self.key, None, BCRYPT_ECCPUBLIC_BLOB, Some(&mut blob), &mut size, 0).ok().unwrap() };
        [&[4], &blob[8..]].concat()
    }

    /// The shared number, the highest byte first.
    pub fn agree(&self, other: &[u8]) -> Vec<u8> {
        assert!(self.is_agreement);
        let head = [BCRYPT_ECDH_PUBLIC_P256_MAGIC.to_le_bytes(), 32_u32.to_le_bytes()].concat();
        let blob = [&head, &other[1..]].concat();
        let mut result = [0; 32];
        // SAFETY: all buffers live through the calls and have their real sizes.
        unsafe {
            let (mut theirs, mut secret, mut size) = Default::default();
            BCryptImportKeyPair(BCRYPT_ECDH_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut theirs, &blob, 0)
                .ok()
                .unwrap();
            BCryptSecretAgreement(self.key, theirs, &mut secret, 0).ok().unwrap();
            BCryptDeriveKey(secret, BCRYPT_KDF_RAW_SECRET, None, Some(&mut result), &mut size, 0).ok().unwrap();
        }
        result.reverse();
        result.to_vec()
    }

    /// Both numbers of a signature.
    pub fn sign(&self, hash: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let (mut signature, mut size) = ([0; 64], 0);
        // SAFETY: the buffer has the size of such a signature.
        unsafe {
            BCryptSignHash(self.key, None, hash, Some(&mut signature), &mut size, BCRYPT_FLAGS(0)).ok().unwrap();
        }
        (signature[..32].to_vec(), signature[32..].to_vec())
    }
}

/// AES that counts, in one direction.
pub struct Cipher {
    key: BCRYPT_KEY_HANDLE,
    counter: u128,
    left: Vec<u8>,
}

impl Cipher {
    pub fn new(key: &[u8], start: &[u8]) -> Self {
        let mut handle = BCRYPT_KEY_HANDLE::default();
        // SAFETY: Windows copies the key.
        unsafe { BCryptGenerateSymmetricKey(BCRYPT_AES_ECB_ALG_HANDLE, &mut handle, None, key, 0).ok().unwrap() };
        Self { key: handle, counter: u128::from_be_bytes(start.try_into().unwrap()), left: Vec::new() }
    }

    /// Hides, or shows what was hidden.
    pub fn turn(&mut self, bytes: &mut [u8]) {
        if self.left.len() < bytes.len() {
            let blocks = (bytes.len() - self.left.len()).div_ceil(16);
            let mut counters = Vec::with_capacity(blocks * 16);
            for _ in 0..blocks {
                counters.extend(self.counter.to_be_bytes());
                self.counter = self.counter.wrapping_add(1);
            }
            let (mut hidden, mut size) = (vec![0; counters.len()], 0);
            // SAFETY: both buffers have the same size, which is whole blocks.
            unsafe {
                BCryptEncrypt(self.key, Some(&counters), None, None, Some(&mut hidden), &mut size, BCRYPT_FLAGS(0))
                    .ok()
                    .unwrap();
            }
            self.left.extend(hidden);
        }
        let hidden = self.left.drain(..bytes.len());
        for (byte, hidden) in bytes.iter_mut().zip(hidden) {
            *byte ^= hidden;
        }
    }
}
