//! Whether an update is from the owner of the app and whole.
//!
//! A release has a small file beside its setup program: a signature, and below it the signed line that
//! says which file it is, how large, and its hash. `installer/sign.ps1` makes it.

use std::{fmt, io::Read, str::FromStr};

use windows::Win32::Security::Cryptography::{
    BCRYPT_ECCKEY_BLOB, BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_ECDSA_PUBLIC_P256_MAGIC,
    BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCryptDestroyKey, BCryptImportKeyPair, BCryptVerifySignature,
};

use super::hash::{Hash, Kind, hash, hex};

const KEY_FILE: &str = include_str!("../../../../installer/update-key.txt");
/// Two numbers of 32 bytes, for the key and for a signature.
const PAIR: usize = 64;
/// No setup program of ours is ever that large.
const MOST_BYTES: u64 = 1 << 30;

/// The part of the owner's key that everybody may know.
#[derive(Clone, Debug)]
pub struct UpdateKey([u8; PAIR]);

/// Such as 0.2.0. A later one is greater.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

/// What the owner signed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedUpdate {
    pub version: Version,
    pub bytes: u64,
    file: String,
    /// SHA-256 in small letters.
    hash: String,
}

impl UpdateKey {
    /// The key inside the app. `None` as long as the owner has not made one.
    pub fn of_the_app() -> Option<Self> {
        Self::read(KEY_FILE)
    }

    /// Reads a file such as `installer/update-key.txt`.
    pub fn read(text: &str) -> Option<Self> {
        let line = text.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with('#'))?;
        pair(line).map(Self)
    }

    /// Whether the owner of this key signed `text`.
    fn has_signed(&self, text: &[u8], signature: &[u8; PAIR]) -> bool {
        let Ok(hash) = hash(Kind::Sha256, text) else { return false };
        let head = BCRYPT_ECCKEY_BLOB { dwMagic: BCRYPT_ECDSA_PUBLIC_P256_MAGIC, cbKey: (PAIR / 2) as u32 };
        let blob = [&head.dwMagic.to_le_bytes()[..], &head.cbKey.to_le_bytes(), &self.0].concat();
        let mut key = BCRYPT_KEY_HANDLE::default();
        // SAFETY: the algorithm is one that Windows always has open. `blob` has the head and size that this kind
        // of key needs, and all bytes outlive the calls. The key is closed once, and only when it was made.
        unsafe {
            if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut key, &blob, 0)
                .is_err()
            {
                return false;
            }
            let is_right = BCryptVerifySignature(key, None, &hash, signature, BCRYPT_FLAGS(0)).is_ok();
            let _ = BCryptDestroyKey(key);
            is_right
        }
    }
}

impl SignedUpdate {
    /// Reads the small file of a release. `None` when the owner did not sign it, or for another kind of PC.
    pub fn read(text: &str, key: &UpdateKey) -> Option<Self> {
        let (signature, signed) = text.split_once('\n')?;
        if !key.has_signed(signed.as_bytes(), &pair(signature.trim_end())?) {
            return None;
        }
        let mut words = signed.strip_suffix('\n')?.split(' ');
        let (file, bytes, hash) = (words.next()?, words.next()?, words.next()?);
        let version = file.strip_prefix("Undofold-")?.strip_suffix(&format!("-{}-setup.exe", architecture()))?;
        let version = version.parse().ok()?;
        let bytes = bytes.parse().ok().filter(|bytes| *bytes <= MOST_BYTES)?;
        let is_whole = words.next().is_none() && hash.len() == 64 && file == setup_name(version);
        is_whole.then(|| Self { version, bytes, file: file.into(), hash: hash.into() })
    }

    /// The name of the setup program.
    pub fn file(&self) -> &str {
        &self.file
    }

    /// Whether `file` is exactly what was signed. Reads all of it.
    pub fn is_right(&self, file: &mut impl Read) -> bool {
        // One byte more, so that a longer file is noticed.
        let mut file = file.take(self.bytes + 1);
        let Ok(mut hash) = Hash::new(Kind::Sha256) else { return false };
        let mut block = vec![0; 1 << 16];
        loop {
            match file.read(&mut block) {
                Ok(0) => break,
                Ok(read) if hash.add(&block[..read]).is_ok() => {}
                _ => return false,
            }
        }
        hash.finish().is_ok_and(|hash| hex(&hash) == self.hash)
    }
}

/// How the small file of a release is called, for this kind of PC.
pub fn signed_name() -> String {
    format!("update-{}.txt", architecture())
}

/// How the setup program of a version is called, for this kind of PC.
pub fn setup_name(version: Version) -> String {
    format!("Undofold-{version}-{}-setup.exe", architecture())
}

fn architecture() -> &'static str {
    if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" }
}

/// 128 hexadecimal digits.
fn pair(text: &str) -> Option<[u8; PAIR]> {
    if text.len() != PAIR * 2 || !text.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let mut pair = [0; PAIR];
    for (byte, at) in pair.iter_mut().zip((0..).step_by(2)) {
        *byte = u8::from_str_radix(text.get(at..at + 2)?, 16).ok()?;
    }
    Some(pair)
}

impl FromStr for Version {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let mut numbers = text.split('.').map(|number| {
            // Only as we write them ourselves, so that each version has one name.
            number.parse().ok().filter(|parsed: &u32| parsed.to_string() == number).ok_or(())
        });
        let mut next = || numbers.next().ok_or(())?;
        let version = Self([next()?, next()?, next()?]);
        if numbers.next().is_some() { Err(()) } else { Ok(version) }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        let [first, second, third] = self.0;
        write!(to, "{first}.{second}.{third}")
    }
}

#[cfg(test)]
#[path = "../../tests/unit/security/update.rs"]
mod tests;
