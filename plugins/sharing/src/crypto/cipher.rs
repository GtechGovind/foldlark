//! AES-256 in CBC mode with PKCS#7 at the end.

use windows::Win32::Security::Cryptography::{
    BCRYPT_AES_CBC_ALG_HANDLE, BCRYPT_BLOCK_PADDING, BCRYPT_KEY_HANDLE, BCryptDecrypt, BCryptEncrypt,
    BCryptGenerateSymmetricKey,
};

use super::{Key, done};
use crate::files::Code;

const BLOCK: usize = 16;

pub fn encrypt(key: &[u8; 32], start: [u8; BLOCK], bytes: &[u8]) -> Result<Vec<u8>, Code> {
    let (key, mut start, mut size) = (self::key(key)?, start, 0);
    let mut to = vec![0; (bytes.len() / BLOCK + 1) * BLOCK];
    // SAFETY: the key is valid and Windows uses only the slices it is given.
    let status = unsafe {
        BCryptEncrypt(key.0, Some(bytes), None, Some(&mut start), Some(&mut to), &mut size, BCRYPT_BLOCK_PADDING)
    };
    done(status)?;
    to.truncate(size as usize);
    Ok(to)
}

/// Check the signature first: an error here may tell an attacker something about the content.
pub fn decrypt(key: &[u8; 32], start: [u8; BLOCK], bytes: &[u8]) -> Result<Vec<u8>, Code> {
    if bytes.is_empty() {
        // Windows would call it right, but there is always at least the padding.
        return Err("crypto_failed");
    }
    let (key, mut start, mut size) = (self::key(key)?, start, 0);
    let mut to = vec![0; bytes.len()];
    // SAFETY: the key is valid and Windows uses only the slices it is given.
    let status = unsafe {
        BCryptDecrypt(key.0, Some(bytes), None, Some(&mut start), Some(&mut to), &mut size, BCRYPT_BLOCK_PADDING)
    };
    done(status)?;
    to.truncate(size as usize);
    Ok(to)
}

fn key(bytes: &[u8; 32]) -> Result<Key, Code> {
    let mut key = BCRYPT_KEY_HANDLE::default();
    // SAFETY: `key` lives during the call, and Windows copies the bytes.
    done(unsafe { BCryptGenerateSymmetricKey(BCRYPT_AES_CBC_ALG_HANDLE, &mut key, None, bytes, 0) })?;
    Ok(Key(key))
}
