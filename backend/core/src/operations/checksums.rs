//! Reads and writes lists of checksums, in the forms other programs use.

use std::path::{Component, Path, PathBuf};

use crate::items::ItemPath;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HashKind {
    #[default]
    Sha256,
    Blake3,
    Md5,
}

impl HashKind {
    pub const ALL: [Self; 3] = [Self::Sha256, Self::Blake3, Self::Md5];

    /// Letters and digits of one checksum.
    pub fn length(self) -> usize {
        match self {
            Self::Sha256 | Self::Blake3 => 64,
            Self::Md5 => 32,
        }
    }

    /// The ending of a list, without its dot.
    pub fn ending(self) -> &'static str {
        match self {
            Self::Sha256 => "sha256",
            Self::Blake3 => "b3",
            Self::Md5 => "md5",
        }
    }

    /// The name at the start of a line such as "SHA256 (file) = ...".
    fn from_label(label: &str) -> Option<Self> {
        match label.to_ascii_uppercase().as_str() {
            "SHA256" | "SHA2-256" => Some(Self::Sha256),
            "BLAKE3" => Some(Self::Blake3),
            "MD5" => Some(Self::Md5),
            _ => None,
        }
    }

    /// The kinds that a checksum in a list called `list` may be, the likely one first.
    fn possible(hash: &str, list: &Path) -> &'static [Self] {
        match hash.len() {
            32 => &[Self::Md5],
            _ => match list_kind(list) {
                Some(Self::Sha256) => &[Self::Sha256],
                Some(Self::Blake3) => &[Self::Blake3],
                // Both look the same.
                _ => &[Self::Sha256, Self::Blake3],
            },
        }
    }
}

/// What one line of a list says about a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    /// From the folder of the list. Never outside of it.
    pub file: PathBuf,
    /// In small letters.
    pub hash: String,
    pub kinds: Vec<HashKind>,
}

/// The kind that the name of a list of checksums tells, such as "disk.iso.sha256" or "SHA256SUMS".
pub fn list_kind(list: &Path) -> Option<HashKind> {
    let name = list.file_name()?.to_str()?.to_ascii_lowercase();
    let name = name.strip_suffix(".txt").unwrap_or(&name);
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    match (ending, name) {
        ("sha256" | "sha256sum" | "sha256sums", _) | (_, "sha256sum" | "sha256sums") => Some(HashKind::Sha256),
        ("b3" | "b3sum" | "b3sums" | "blake3", _) | (_, "b3sum" | "b3sums") => Some(HashKind::Blake3),
        ("md5" | "md5sum" | "md5sums", _) | (_, "md5sum" | "md5sums") => Some(HashKind::Md5),
        _ => None,
    }
}

/// Every line of a list that names a checksum, and how many others could not be used.
///
/// A file name that leads out of the folder of the list is not used. The list may come from a stranger.
pub fn read_list(text: &str, list: &Path) -> (Vec<Expected>, usize) {
    let (mut found, mut others) = (Vec::new(), 0);
    for line in text.lines().map(str::trim_end).filter(|line| !line.trim().is_empty() && !line.starts_with(['#', ';']))
    {
        match read_line(line, list) {
            Some(expected) => found.push(expected),
            None => others += 1,
        }
    }
    (found, others)
}

fn read_line(line: &str, list: &Path) -> Option<Expected> {
    // A backslash at the start says that the name is written with signs such as "\n".
    let (line, is_escaped) = line.strip_prefix('\\').map_or((line, false), |line| (line, true));
    let (hash, name, kind) = match labelled(line) {
        Some((kind, name, hash)) => (hash, name, Some(kind)),
        None => {
            let (hash, name) = line.split_once([' ', '\t']).unwrap_or((line, ""));
            // A star marks a file that was read as it is. We always do.
            let name = name.trim_start();
            (hash, name.strip_prefix('*').unwrap_or(name), None)
        }
    };
    if !is_hash(hash) || kind.is_some_and(|kind| kind.length() != hash.len()) {
        return None;
    }
    let name = match name {
        // Only the checksum is there. Then the name of the list says which file it is for.
        "" => list.file_stem()?.to_str()?.to_owned(),
        name if is_escaped => unescape(name),
        name => name.to_owned(),
    };
    let kinds = kind.map_or_else(|| HashKind::possible(hash, list).to_vec(), |kind| vec![kind]);
    Some(Expected { file: inside(&name)?, hash: hash.to_ascii_lowercase(), kinds })
}

/// "SHA256 (name) = hash"
fn labelled(line: &str) -> Option<(HashKind, &str, &str)> {
    let (label, rest) = line.split_once(" (")?;
    let (name, hash) = rest.rsplit_once(") = ")?;
    Some((HashKind::from_label(label)?, name, hash.trim()))
}

pub fn is_hash(text: &str) -> bool {
    HashKind::ALL.iter().any(|kind| kind.length() == text.len()) && text.bytes().all(|sign| sign.is_ascii_hexdigit())
}

fn unescape(name: &str) -> String {
    let mut text = String::with_capacity(name.len());
    let mut signs = name.chars();
    while let Some(sign) = signs.next() {
        match (sign, sign == '\\') {
            (_, true) => match signs.next() {
                Some('n') => text.push('\n'),
                Some('r') => text.push('\r'),
                Some(other) => text.push(other),
                None => text.push('\\'),
            },
            _ => text.push(sign),
        }
    }
    text
}

/// The name as a path below the folder of the list, or `None` when it leads elsewhere.
fn inside(name: &str) -> Option<PathBuf> {
    let name = name.replace('/', "\\");
    let mut path = PathBuf::new();
    for part in Path::new(&name).components() {
        match part {
            // "a.txt:hidden" would be a part of a file that nobody sees.
            Component::Normal(part) if !part.to_string_lossy().contains(':') => path.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!path.as_os_str().is_empty()).then_some(path)
}

/// A list that every program for checksums can read. Names go with slashes, as in other systems.
pub fn write_list<'a>(lines: impl IntoIterator<Item = (&'a str, &'a Path)>) -> String {
    let line = |(hash, name): (&str, &Path)| format!("{hash} *{}\n", name.to_string_lossy().replace('\\', "/"));
    lines.into_iter().map(line).collect()
}

/// The deepest folder that all of these are in. A list there can name each of them. None when they are on several drives.
pub fn list_folder(items: &[ItemPath]) -> Option<&Path> {
    let mut folders = items.first()?.parent()?.ancestors();
    folders.find(|folder| items.iter().all(|item| item.starts_with(folder)))
}

#[cfg(test)]
#[path = "../../tests/unit/operations/checksums.rs"]
mod tests;
