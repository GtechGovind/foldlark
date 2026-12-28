//! Paths as the address bar reads and shows them.

use crate::items::ItemPath;
use std::path::{Component, Path, Prefix};

/// One part of the address bar: what it says and the folder it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressPart {
    pub name: String,
    pub folder: ItemPath,
}

/// Splits a folder into parts, the drive or network share first.
pub fn address_parts(folder: &Path) -> Vec<AddressPart> {
    let part = |folder: &Path| AddressPart { name: part_name(folder), folder: folder.to_owned() };
    if let Some(server) = server_name(folder) {
        return vec![AddressPart { name: format!(r"\\{server}"), folder: folder.to_owned() }];
    }
    let mut parts: Vec<AddressPart> = folder.ancestors().filter(|part| *part != Path::new("")).map(part).collect();
    parts.reverse();
    parts
}

fn part_name(folder: &Path) -> String {
    if let Some(name) = folder.file_name() {
        return name.to_string_lossy().into_owned();
    }
    let Some(Component::Prefix(prefix)) = folder.components().next() else {
        return folder.to_string_lossy().into_owned();
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => format!("{}:", letter as char),
        // The folders of a Linux system on this PC.
        Prefix::UNC(server, system) if ["wsl.localhost", "wsl$"].iter().any(|own| server.eq_ignore_ascii_case(own)) => {
            system.to_string_lossy().into_owned()
        }
        // What the user calls the server.
        Prefix::DeviceNS(name) => name.to_string_lossy().trim_start_matches('@').to_owned(),
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            format!(r"\\{}\{}", server.to_string_lossy(), share.to_string_lossy())
        }
        _ => prefix.as_os_str().to_string_lossy().into_owned(),
    }
}

/// The PC, when `path` names only that, such as `\\server`. Rust and Windows see no full path in it.
pub fn server_name(path: &Path) -> Option<&str> {
    let name = path.to_str()?.strip_prefix(r"\\")?.trim_end_matches('\\');
    let is_name = !name.is_empty() && !name.contains(['\\', '/', '?']) && name != ".";
    is_name.then_some(name)
}

/// Cleans a typed or pasted path. `None` when it is not a full path.
///
/// Takes away quotes and spaces around it, the unseen mark that Windows' own property
/// window puts in front of a copied path, and `..` parts.
pub fn typed_path(text: &str) -> Option<ItemPath> {
    let text = text.trim_matches(|letter: char| letter.is_whitespace() || letter == '"' || letter == '\u{202A}');
    let slashes = text.replace('/', r"\");
    if let Some(server) = server_name(Path::new(&slashes)) {
        return Some(format!(r"\\{server}").into());
    }
    let mut path = ItemPath::new();
    for part in Path::new(text).components() {
        match part {
            Component::ParentDir => {
                path.pop();
            }
            _ => path.push(part),
        }
    }
    // "C:" alone means whatever folder the program last used there. People mean the drive.
    if text.len() == 2 && text.ends_with(':') {
        path.push(r"\");
    }
    path.is_absolute().then_some(path)
}

/// The folder itself or the closest one above it that `exists`, for a place that was deleted.
pub fn nearest_folder(folder: &Path, exists: impl Fn(&Path) -> bool) -> Option<ItemPath> {
    folder.ancestors().find(|folder| exists(folder)).map(Path::to_owned)
}

#[cfg(test)]
#[path = "../../tests/unit/navigation/address.rs"]
mod tests;
