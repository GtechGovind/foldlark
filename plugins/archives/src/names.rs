//! Turns the names in an archive into names that are safe on this PC, or refuses them.

use std::collections::HashMap;

use backend_core::{
    items::ItemKind,
    operations::{
        OperationError,
        names::{check_name, keep_both_name},
    },
};

/// It would lead out of the folder, or into a hidden stream of another file.
pub const UNSAFE: &str = "archive_unsafe_name";
/// Windows would talk to a device instead of making a file.
pub const DEVICE: &str = "archive_device_name";
/// A file and a folder want the same name.
pub const TWICE: &str = "archive_name_twice";
pub const TOO_LONG: &str = "name_too_long";
/// In letters, for the whole path inside the archive.
const LONGEST: usize = 16_000;
/// Folders in folders. No real archive has more.
const DEEPEST: usize = 250;

/// The parts of `raw`, joined with `/`. Empty for the archive's own top folder.
///
/// What could lead out of the folder is refused. Harmless signs that Windows does not allow become `_`.
pub fn clean(raw: &str) -> Result<String, &'static str> {
    if raw.len() > LONGEST {
        return Err(TOO_LONG);
    }
    let is_separator = |letter| matches!(letter, '/' | '\\');
    if raw.starts_with(is_separator) {
        return Err(UNSAFE);
    }
    let mut clean = String::with_capacity(raw.len());
    for (depth, part) in raw.split(is_separator).filter(|part| !matches!(*part, "" | ".")).enumerate() {
        if depth == DEEPEST {
            return Err(TOO_LONG);
        }
        // A colon is a drive letter or an alternate stream.
        if part == ".." || part.contains(':') {
            return Err(UNSAFE);
        }
        // Windows drops dots and spaces at the end, and would then write to another file.
        let end = part.trim_end_matches(['.', ' ']).len();
        let part: String = part
            .char_indices()
            .map(|(at, letter)| {
                let is_bad = at >= end || letter.is_control() || matches!(letter, '<' | '>' | '"' | '|' | '?' | '*');
                if is_bad { '_' } else { letter }
            })
            .collect();
        match check_name(&part) {
            Ok(()) => {}
            Err(OperationError::ReservedName) => return Err(DEVICE),
            Err(OperationError::NameTooLong) => return Err(TOO_LONG),
            Err(_) => return Err(UNSAFE),
        }
        if !clean.is_empty() {
            clean.push('/');
        }
        clean.push_str(&part);
    }
    Ok(clean)
}

/// The name without the folders before it, and those folders.
pub fn split(name: &str) -> (&str, &str) {
    name.rsplit_once('/').unwrap_or(("", name))
}

/// The same for names that Windows treats as one.
pub fn key(name: &str) -> String {
    name.to_lowercase()
}

/// `name` below `folder`, or `None` when it is somewhere else. Empty for `folder` itself.
pub fn below<'a>(name: &'a str, folder: &str) -> Option<&'a str> {
    if folder.is_empty() {
        return Some(name);
    }
    let start = name.get(..folder.len()).filter(|start| key(start) == key(folder))?;
    let rest = &name[start.len()..];
    if rest.is_empty() { Some(rest) } else { rest.strip_prefix('/') }
}

/// Gives every entry of one archive a name of its own.
///
/// Listing and unpacking meet the entries in the same order, so both give the same names.
#[derive(Default)]
pub struct Names(HashMap<String, ItemKind>);

impl Names {
    /// `name` as it is, or with a number when an entry before has it.
    pub fn give(&mut self, name: &str, kind: ItemKind) -> Result<String, &'static str> {
        let (folder, own) = split(name);
        self.add_folder(folder)?;
        match (self.0.get(&key(name)), kind) {
            (None, _) => {}
            (Some(ItemKind::Folder), ItemKind::Folder) => return Ok(name.into()),
            (Some(ItemKind::File), ItemKind::File) => {
                let full = |own: &str| if folder.is_empty() { own.into() } else { format!("{folder}/{own}") };
                let free = full(&keep_both_name(own, kind, &|own| self.0.contains_key(&key(&full(own)))));
                self.0.insert(key(&free), kind);
                return Ok(free);
            }
            _ => return Err(TWICE),
        }
        self.0.insert(key(name), kind);
        Ok(name.into())
    }

    /// Archives need not name the folders their files are in.
    fn add_folder(&mut self, mut folder: &str) -> Result<(), &'static str> {
        while !folder.is_empty() {
            match self.0.insert(key(folder), ItemKind::Folder) {
                Some(ItemKind::Folder) => return Ok(()),
                Some(ItemKind::File) => {
                    self.0.insert(key(folder), ItemKind::File);
                    return Err(TWICE);
                }
                None => folder = split(folder).0,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/names.rs"]
mod tests;
