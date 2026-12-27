//! Compares paths the way Windows does, by text only.

use std::path::{Component, Path, Prefix};

/// Capital and small letters are the same.
pub fn fold(text: &str) -> String {
    text.chars().map(capital).collect()
}

/// Windows compares letter by letter and pairs each capital with one small letter. Letters outside such a pair
/// stay as they are: the German sharp s, the Turkish i without a dot, and all beyond the first 65,536.
fn capital(letter: char) -> char {
    if letter.is_ascii() {
        return letter.to_ascii_uppercase();
    }
    let mut upper = letter.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(one), None) if letter <= '\u{FFFF}' && one.to_lowercase().eq([letter]) => one,
        _ => letter,
    }
}

/// The drive or share, then each folder, ready to compare. The long form `\\?\C:\` equals `C:\`.
pub fn parts(path: &Path) -> Vec<String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => parts.push(match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => fold(&format!("{}:", char::from(letter))),
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                    fold(&format!(r"\\{}\{}", server.to_string_lossy(), share.to_string_lossy()))
                }
                _ => fold(&prefix.as_os_str().to_string_lossy()),
            }),
            // Windows drops dots and spaces at the end of a name.
            Component::Normal(name) => parts.push(fold(name.to_string_lossy().trim_end_matches(['.', ' ']))),
            // The drive itself has no parent.
            Component::ParentDir if parts.len() > 1 => drop(parts.pop()),
            Component::ParentDir | Component::CurDir | Component::RootDir => {}
        }
    }
    parts
}

/// True when `inner` is `outer` or anything below it.
pub fn is_inside(inner: &Path, outer: &Path) -> bool {
    parts(inner).starts_with(&parts(outer))
}

/// True when both are the same place.
pub fn is_same(one: &Path, other: &Path) -> bool {
    parts(one) == parts(other)
}
