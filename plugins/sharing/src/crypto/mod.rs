//! Cryptography, all of it done by Windows (BCrypt).

mod agreement;
mod cipher;
mod digest;

pub use agreement::KeyPair;
pub use cipher::{decrypt, encrypt};
pub use digest::{hkdf, hmac, sha256, sha512};

use windows::Win32::{
    Foundation::NTSTATUS,
    Security::Cryptography::{BCRYPT_KEY_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptDestroyKey, BCryptGenRandom},
};

use crate::files::Code;

/// Bytes nobody can guess.
pub fn random<const N: usize>() -> Result<[u8; N], Code> {
    let mut bytes = [0; N];
    // SAFETY: Windows fills exactly the bytes it is given.
    done(unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) })?;
    Ok(bytes)
}

/// Compares without telling by the time it takes how much was right.
pub fn same(one: &[u8], other: &[u8]) -> bool {
    one.len() == other.len() && one.iter().zip(other).fold(0, |sum, (one, other)| sum | (one ^ other)) == 0
}

/// Base64 for addresses, without `=` at the end (RFC 4648, section 5).
pub fn text(bytes: &[u8]) -> String {
    let sign = |number: u32| char::from(SIGNS[(number & 63) as usize]);
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let number = (0..3).fold(0, |sum, at| sum << 8 | u32::from(three.get(at).copied().unwrap_or(0)));
        text.extend((0..=three.len()).map(|at| sign(number >> (18 - 6 * at))));
    }
    text
}

/// The way back. `None` for anything that is not such a text.
pub fn bytes(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut bytes = Vec::with_capacity(text.len());
    for four in text.as_bytes().chunks(4) {
        if four.len() == 1 {
            return None;
        }
        let mut number = 0;
        for at in 0..4 {
            let part = four.get(at).map_or(Some(0), |sign| SIGNS.iter().position(|known| known == sign))?;
            number = number << 6 | part as u32;
        }
        bytes.extend(&number.to_be_bytes()[1..four.len()]);
    }
    Some(bytes)
}

const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// A key that Windows holds for us.
struct Key(BCRYPT_KEY_HANDLE);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and nobody uses it after this.
        let _ = unsafe { BCryptDestroyKey(self.0) };
    }
}

fn done(status: NTSTATUS) -> Result<(), Code> {
    status.ok().map_err(|_| "crypto_failed")
}

#[cfg(test)]
#[path = "../../tests/unit/crypto/mod.rs"]
mod tests;
