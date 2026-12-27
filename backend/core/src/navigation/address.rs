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
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            format!(r"\\{}\{}", server.to_string_lossy(), share.to_string_lossy())
        }
        _ => prefix.as_os_str().to_string_lossy().into_owned(),
    }
}

/// Cleans a typed or pasted path. `None` when it is not a full path.
///
/// Takes away quotes and spaces around it, the unseen mark that Windows' own property
/// window puts in front of a copied path, and `..` parts.
pub fn typed_path(text: &str) -> Option<ItemPath> {
    let text = text.trim_matches(|letter: char| letter.is_whitespace() || letter == '"' || letter == '\u{202A}');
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
mod tests {
    use super::*;

    #[test]
    fn each_part_opens_its_folder() {
        for (path, names) in [
            (r"C:\one\two", vec!["C:", "one", "two"]),
            (r"C:\", vec!["C:"]),
            (r"\\?\C:\one", vec!["C:", "one"]),
            (r"\\server\share\one", vec![r"\\server\share", "one"]),
            (r"\\?\UNC\server\share\one", vec![r"\\server\share", "one"]),
        ] {
            let parts = address_parts(Path::new(path));
            assert_eq!(parts.iter().map(|part| part.name.as_str()).collect::<Vec<_>>(), names);
            assert_eq!(parts.last().unwrap().folder, Path::new(path));
            assert!(parts.windows(2).all(|pair| pair[1].folder.parent() == Some(&pair[0].folder)));
        }
    }

    #[test]
    fn pasted_paths_are_cleaned() {
        for (text, path) in [
            (r#" "C:\My Files\a" "#, r"C:\My Files\a"),
            ("\u{202A}C:\\a\r\n", r"C:\a"),
            (r#"" C:\a ""#, r"C:\a"),
            ("C:/a//b/", r"C:\a\b"),
            (r"C:\a\.\..\b", r"C:\b"),
            (r"C:\..\..", r"C:\"),
            ("c:", r"c:\"),
            (r"\\server\share\a", r"\\server\share\a"),
            (r"\\?\C:\odd. ", r"\\?\C:\odd."),
            (r"C:\it's", r"C:\it's"),
        ] {
            assert_eq!(typed_path(text).unwrap().as_os_str(), path, "{text}");
        }
        for text in ["", "  ", "\"\"", "docs", r"C:docs", r"\docs", ".."] {
            assert_eq!(typed_path(text), None, "{text}");
        }
    }

    #[test]
    fn a_deleted_folder_leads_to_the_nearest_one() {
        let exists = |folder: &Path| folder == Path::new(r"C:\a") || folder == Path::new(r"C:\");
        assert_eq!(nearest_folder(Path::new(r"C:\a\b\c"), exists), Some(r"C:\a".into()));
        assert_eq!(nearest_folder(Path::new(r"D:\a"), exists), None);
    }
}
