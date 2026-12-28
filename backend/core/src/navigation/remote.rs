//! Places on other computers as paths, such as `\\.\@Office\folder\file`.
//!
//! Windows has no device with such a name, so a path that ends up with Windows by mistake finds nothing and asks
//! no network. Everything that works with paths, such as the folder above, works with these too.

use std::path::{Component, Path, PathBuf, Prefix};

const START: &str = r"\\.\@";
/// Characters that Windows does not allow in a name are kept in a part of Unicode that is for private use, each
/// this much further on. Linux folders in Windows have the same rule.
const PRIVATE: u32 = 0xF000;

/// `inside` has `/` between names and none at its ends, with every name as [`to_name`] gives it.
pub fn remote_path(server: &str, inside: &str) -> PathBuf {
    let mut path = PathBuf::from(format!("{START}{server}\\"));
    path.extend(inside.split('/').filter(|name| !name.is_empty()));
    path
}

/// The name of the server, and the rest as [`remote_path`] takes it. `None` for every other path.
pub fn split_remote(path: &Path) -> Option<(String, String)> {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else { return None };
    let Prefix::DeviceNS(name) = prefix.kind() else { return None };
    let server = name.to_str()?.strip_prefix('@')?.to_owned();
    let mut inside: Vec<&str> = Vec::new();
    for part in parts {
        match part {
            Component::Normal(name) => inside.push(name.to_str()?),
            Component::ParentDir => drop(inside.pop()?),
            _ => {}
        }
    }
    Some((server, inside.join("/")))
}

pub fn is_remote(path: &Path) -> bool {
    path.as_os_str().as_encoded_bytes().starts_with(START.as_bytes())
}

/// Whether a server may be called this. Its name is a part of paths.
pub fn is_server_name(name: &str) -> bool {
    !name.is_empty() && name.trim() == name && name.chars().count() <= 64 && to_name(name.as_bytes()) == name
}

/// A name from a server as a name that Windows allows. [`from_name`] gives back every byte.
pub fn to_name(bytes: &[u8]) -> String {
    let moved = |byte: u8| char::from_u32(PRIVATE + u32::from(byte)).unwrap_or('_');
    let mut name = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        let safe = |letter: char| match letter {
            '\0'..='\x1F' | '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => moved(letter as u8),
            other => other,
        };
        name.extend(chunk.valid().chars().map(safe));
        name.extend(chunk.invalid().iter().copied().map(moved));
    }
    // Windows drops these at the end of a name.
    if let Some(last @ ('.' | ' ')) = name.chars().last() {
        name.pop();
        name.push(moved(last as u8));
    }
    name
}

/// The bytes that the server knows.
pub fn from_name(name: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(name.len());
    for letter in name.chars() {
        match u32::from(letter).checked_sub(PRIVATE).and_then(|byte| u8::try_from(byte).ok()) {
            Some(byte) => bytes.push(byte),
            None => bytes.extend(letter.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    bytes
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/remote.rs"]
mod tests;
