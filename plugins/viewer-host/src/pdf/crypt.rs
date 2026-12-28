//! Opens the streams of a PDF file that is protected with a password.

use windows::Win32::Security::Cryptography::{
    BCRYPT_AES_ALGORITHM, BCRYPT_ALG_HANDLE, BCRYPT_CHAIN_MODE_CBC, BCRYPT_CHAINING_MODE, BCRYPT_FLAGS,
    BCRYPT_KEY_HANDLE, BCRYPT_MD5_ALG_HANDLE, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS, BCRYPT_SHA256_ALG_HANDLE,
    BCRYPT_SHA384_ALG_HANDLE, BCRYPT_SHA512_ALG_HANDLE, BCryptCloseAlgorithmProvider, BCryptDecrypt, BCryptDestroyKey,
    BCryptEncrypt, BCryptGenerateSymmetricKey, BCryptHash, BCryptOpenAlgorithmProvider, BCryptSetProperty,
};

use super::object::{Dict, Object};

/// Fills up a password that is too short, as the format says.
const PADDING: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08, 0x2E, 0x2E, 0x00,
    0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];
const BLOCK: usize = 16;

#[derive(Clone, Copy, PartialEq)]
enum Cipher {
    None,
    Rc4,
    /// The key differs for each object.
    Aes128,
    Aes256,
}

pub struct Crypt {
    pub key: Vec<u8>,
    cipher: Cipher,
}

impl Crypt {
    /// `facts` are what the file says about its protection. `None` when the password does not fit, or when it
    /// is a kind that we do not know.
    pub fn new(facts: &Dict, id: &[u8], password: &str) -> Option<Self> {
        let number = |name: &str| facts.get(name).and_then(Object::number).map(|number| number as i64);
        let version = number("V")?;
        let revision = number("R")?;
        let cipher = match version {
            1 | 2 => Cipher::Rc4,
            4 | 5 => {
                let filter = facts.get("StmF").and_then(Object::name).unwrap_or("Identity");
                let filters = facts.get("CF").and_then(Object::dict);
                let method = filters.and_then(|all| all.get(filter)?.dict()?.get("CFM")?.name());
                match method {
                    Some("V2") => Cipher::Rc4,
                    Some("AESV2") => Cipher::Aes128,
                    Some("AESV3") => Cipher::Aes256,
                    _ => Cipher::None,
                }
            }
            _ => return None,
        };
        let owner = facts.get("O")?.text()?;
        let user = facts.get("U")?.text()?;
        if revision >= 5 {
            let wrapped = |name: &str| facts.get(name)?.text();
            let key = key_256(password, revision, (owner, wrapped("OE")?), (user, wrapped("UE")?))?;
            return Some(Self { key, cipher });
        }
        let size = if version == 1 { 5 } else { number("Length").unwrap_or(40).clamp(40, 128) as usize / 8 };
        let size = if version == 4 { 16 } else { size };
        let hides_facts = !matches!(facts.get("EncryptMetadata"), Some(Object::Word(word)) if word == b"false");
        let old = Old { owner, user, id, rights: number("P")? as u32, revision, size, hides_facts };
        // A letter that does not fit into one byte cannot be in such a password.
        let password: Vec<u8> = password.chars().map(|letter| u8::try_from(letter).unwrap_or(b'?')).collect();
        let key = old.key(&password).or_else(|| old.key(&old.user_password(&password)))?;
        Some(Self { key, cipher })
    }

    /// The bytes of a stream that belongs to the object `number`.
    pub fn open(&self, bytes: &[u8], number: u32, generation: u32) -> Vec<u8> {
        if self.cipher == Cipher::None {
            return bytes.to_vec();
        }
        let mut key = self.key.clone();
        if self.cipher != Cipher::Aes256 {
            key.extend(&number.to_le_bytes()[..3]);
            key.extend(&generation.to_le_bytes()[..2]);
            if self.cipher == Cipher::Aes128 {
                key.extend(b"sAlT");
            }
            key = md5(&key);
            key.truncate((self.key.len() + 5).min(16));
        }
        if self.cipher == Cipher::Rc4 {
            return rc4(&key, bytes);
        }
        let Some((start, rest)) = bytes.split_at_checked(BLOCK) else { return Vec::new() };
        let whole = rest.len() - rest.len() % BLOCK;
        let mut open = aes(&key, start, &rest[..whole], false).unwrap_or_default();
        // The last byte says how many were added to fill the block.
        let added = open.last().copied().map_or(0, usize::from).min(BLOCK);
        open.truncate(open.len() - added);
        open
    }
}

/// Protection before AES with 256 bits.
struct Old<'a> {
    owner: &'a [u8],
    user: &'a [u8],
    id: &'a [u8],
    rights: u32,
    revision: i64,
    size: usize,
    hides_facts: bool,
}

impl Old<'_> {
    /// `None` when it is not the password of the user.
    fn key(&self, password: &[u8]) -> Option<Vec<u8>> {
        let mut all = padded(password);
        all.extend(self.owner.get(..32)?);
        all.extend(self.rights.to_le_bytes());
        all.extend(self.id);
        if self.revision >= 4 && !self.hides_facts {
            all.extend([0xFF; 4]);
        }
        let mut key = md5(&all);
        if self.revision >= 3 {
            for _ in 0..50 {
                key = md5(&key[..self.size]);
            }
        }
        key.truncate(self.size);
        let proof = if self.revision >= 3 {
            let mut proof = md5(&[&PADDING, self.id].concat());
            for round in 0..20 {
                proof = rc4(&key.iter().map(|byte| byte ^ round).collect::<Vec<_>>(), &proof);
            }
            proof
        } else {
            rc4(&key, &PADDING)
        };
        self.user.starts_with(&proof).then_some(key)
    }

    /// The password of the owner opens the one of the user.
    fn user_password(&self, password: &[u8]) -> Vec<u8> {
        let mut key = md5(&padded(password));
        let mut rounds = 1;
        if self.revision >= 3 {
            for _ in 0..50 {
                key = md5(&key);
            }
            rounds = 20;
        }
        key.truncate(self.size);
        let mut open = self.owner.to_vec();
        for round in (0..rounds).rev() {
            open = rc4(&key.iter().map(|byte| byte ^ round).collect::<Vec<_>>(), &open);
        }
        open
    }
}

fn padded(password: &[u8]) -> Vec<u8> {
    password.iter().chain(&PADDING).take(32).copied().collect()
}

/// `owner` and `user` are each a proof and the key, hidden with their password.
fn key_256(password: &str, revision: i64, owner: (&[u8], &[u8]), user: (&[u8], &[u8])) -> Option<Vec<u8>> {
    let password = &password.as_bytes()[..password.len().min(127)];
    let who = user.0.get(..48)?;
    for ((proof, hidden), more) in [(user, &[][..]), (owner, who)] {
        let proof = proof.get(..48)?;
        let (hash, rest) = proof.split_at(32);
        let (check, salt) = rest.split_at(8);
        if hash_256(password, check, more, revision)? == hash {
            let key = hash_256(password, salt, more, revision)?;
            return aes(&key, &[0; BLOCK], hidden.get(..32)?, false);
        }
    }
    None
}

fn hash_256(password: &[u8], salt: &[u8], more: &[u8], revision: i64) -> Option<Vec<u8>> {
    let mut hash = sha256(&[password, salt, more].concat());
    if revision < 6 {
        return Some(hash);
    }
    let mut round = 0;
    loop {
        let all = [password, &hash, more].concat().repeat(64);
        let mixed = aes(&hash[..16], &hash[16..32], &all, true)?;
        hash = match mixed[..16].iter().map(|byte| u32::from(*byte)).sum::<u32>() % 3 {
            0 => sha256(&mixed),
            1 => digest::<48>(BCRYPT_SHA384_ALG_HANDLE, &mixed),
            _ => digest::<64>(BCRYPT_SHA512_ALG_HANDLE, &mixed),
        };
        round += 1;
        if round >= 64 && u32::from(*mixed.last()?) <= round - 32 {
            hash.truncate(32);
            return Some(hash);
        }
    }
}

fn md5(bytes: &[u8]) -> Vec<u8> {
    digest::<16>(BCRYPT_MD5_ALG_HANDLE, bytes)
}

pub fn sha256(bytes: &[u8]) -> Vec<u8> {
    digest::<32>(BCRYPT_SHA256_ALG_HANDLE, bytes)
}

fn digest<const SIZE: usize>(kind: BCRYPT_ALG_HANDLE, bytes: &[u8]) -> Vec<u8> {
    let mut hash = vec![0; SIZE];
    // SAFETY: the handle is a constant of Windows, and `hash` has the size of its kind. It does not fail for a
    // kind that Windows has, and a wrong hash would only mean a wrong password.
    let _ = unsafe { BCryptHash(kind, None, bytes, &mut hash) };
    hash
}

fn rc4(key: &[u8], bytes: &[u8]) -> Vec<u8> {
    let mut state: [u8; 256] = std::array::from_fn(|at| at as u8);
    let mut other = 0_u8;
    for at in 0..256 {
        other = other.wrapping_add(state[at]).wrapping_add(key[at % key.len()]);
        state.swap(at, usize::from(other));
    }
    let (mut at, mut other) = (0_u8, 0_u8);
    let next = |byte: &u8| {
        at = at.wrapping_add(1);
        other = other.wrapping_add(state[usize::from(at)]);
        state.swap(usize::from(at), usize::from(other));
        byte ^ state[usize::from(state[usize::from(at)].wrapping_add(state[usize::from(other)]))]
    };
    bytes.iter().map(next).collect()
}

/// `bytes` must be whole blocks.
pub fn aes(key: &[u8], start: &[u8], bytes: &[u8], hide: bool) -> Option<Vec<u8>> {
    let mut start = start.to_vec();
    let mut out = vec![0; bytes.len()];
    let mut count = 0;
    let (mut kind, mut handle) = (BCRYPT_ALG_HANDLE::default(), BCRYPT_KEY_HANDLE::default());
    let mode: Vec<u8> =
        // SAFETY: a constant of Windows that ends with a zero.
        unsafe { BCRYPT_CHAIN_MODE_CBC.as_wide() }.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect();
    // SAFETY: the pointers are to locals, `out` is as large as `bytes`, and both handles are closed once.
    unsafe {
        let options = BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0);
        BCryptOpenAlgorithmProvider(&mut kind, BCRYPT_AES_ALGORITHM, None, options).ok().ok()?;
        let made = BCryptSetProperty(kind.into(), BCRYPT_CHAINING_MODE, &mode, 0)
            .ok()
            .and_then(|()| BCryptGenerateSymmetricKey(kind, &mut handle, None, key, 0).ok())
            .and_then(|()| {
                let act = if hide { BCryptEncrypt } else { BCryptDecrypt };
                let done =
                    act(handle, Some(bytes), None, Some(&mut start), Some(&mut out), &mut count, BCRYPT_FLAGS(0)).ok();
                let _ = BCryptDestroyKey(handle);
                done
            });
        let _ = BCryptCloseAlgorithmProvider(kind, 0);
        made.ok()?;
    }
    Some(out)
}

#[cfg(test)]
#[path = "../../tests/unit/pdf/crypt.rs"]
mod tests;
