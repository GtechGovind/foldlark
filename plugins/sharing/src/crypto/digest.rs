//! Digests, and keys made from them.

use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_HMAC_SHA256_ALG_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCRYPT_SHA512_ALG_HANDLE, BCryptHash,
};

use super::done;
use crate::files::Code;

pub fn sha256(bytes: &[u8]) -> Result<[u8; 32], Code> {
    digest(BCRYPT_SHA256_ALG_HANDLE, None, bytes)
}

pub fn sha512(bytes: &[u8]) -> Result<[u8; 64], Code> {
    digest(BCRYPT_SHA512_ALG_HANDLE, None, bytes)
}

/// HMAC with SHA-256.
pub fn hmac(key: &[u8], bytes: &[u8]) -> Result<[u8; 32], Code> {
    digest(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(key), bytes)
}

/// HKDF with SHA-256 (RFC 5869), of which 32 bytes are always enough here.
pub fn hkdf(secret: &[u8], salt: &[u8], purpose: &[u8]) -> Result<[u8; 32], Code> {
    hmac(&hmac(salt, secret)?, &[purpose, &[1]].concat())
}

fn digest<const N: usize>(way: BCRYPT_ALG_HANDLE, key: Option<&[u8]>, bytes: &[u8]) -> Result<[u8; N], Code> {
    let mut digest = [0; N];
    // SAFETY: Windows reads and writes only the slices it is given.
    done(unsafe { BCryptHash(way, key, bytes, &mut digest) })?;
    Ok(digest)
}
