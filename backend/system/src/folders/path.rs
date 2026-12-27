//! Opens any folder Windows can hold: long paths, trailing dots and reserved names.

use super::FolderError;
use crate::drives;
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Component, Path, PathBuf, Prefix},
};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAGS_AND_ATTRIBUTES, FILE_LIST_DIRECTORY};

/// The `\\?\` form of a full path, which Windows uses exactly as written.
///
/// Without it Windows drops trailing dots, treats `CON` as a device and stops at 260 letters.
pub fn long_path(path: &Path) -> Result<PathBuf, FolderError> {
    // Windows would stop reading at a zero and open a different folder.
    if path.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err(FolderError::BadPath);
    }
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else { return Err(FolderError::BadPath) };
    let mut long = match prefix.kind() {
        Prefix::Verbatim(_) | Prefix::VerbatimDisk(_) | Prefix::VerbatimUNC(..) => return Ok(path.to_owned()),
        Prefix::Disk(letter) if path.has_root() => PathBuf::from(format!(r"\\?\{}:\", char::from(letter))),
        Prefix::UNC(server, share) if !share.is_empty() => {
            let mut root = OsString::from(r"\\?\UNC\");
            root.push(server);
            root.push(r"\");
            root.push(share);
            root.push(r"\");
            PathBuf::from(root)
        }
        _ => return Err(FolderError::BadPath),
    };
    // `..` has no meaning in the long form, so it is worked out here.
    for part in parts {
        match part {
            // Pushing a name such as `D:` would replace the whole path and lead to another drive.
            Component::Normal(name) if matches!(Path::new(name).components().next(), Some(Component::Prefix(_))) => {
                return Err(FolderError::BadPath);
            }
            Component::Normal(name) => long.push(name),
            Component::ParentDir => _ = long.pop(),
            Component::Prefix(_) | Component::RootDir | Component::CurDir => {}
        }
    }
    Ok(long)
}

/// Opens a folder for listing or watching. Others may still rename or delete it.
pub(super) fn open_folder(folder: &Path, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Result<File, FolderError> {
    let mut path = long_path(folder)?;
    // The last `\` makes Windows refuse a file, so a cloud file is never opened by mistake.
    path.push("");
    drives::hide_no_disk_window();
    let opened = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | flags).0)
        .open(&path);
    opened.map_err(|error| match FolderError::from(error) {
        FolderError::NotFound if is_on_missing_drive(&path) => FolderError::DriveGone,
        reason => reason,
    })
}

/// Windows says "not found" for a missing drive too. The user needs to know which it is.
fn is_on_missing_drive(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else { return false };
    matches!(prefix.kind(), Prefix::VerbatimDisk(letter) if !drives::has_letter(letter))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(path: &str) -> Option<String> {
        long_path(Path::new(path)).ok().map(|path| path.to_str().unwrap().to_owned())
    }

    #[test]
    fn full_paths_get_the_long_form() {
        for (path, expected) in [
            (r"C:\", r"\\?\C:\"),
            ("C:/a/b/", r"\\?\C:\a\b"),
            (r"C:\a\.\b\..\c", r"\\?\C:\a\c"),
            (r"C:\..\..\a", r"\\?\C:\a"),
            (r"C:\dots...\CON", r"\\?\C:\dots...\CON"),
            (r"C:\space ", r"\\?\C:\space "),
            (r"\\server\share", r"\\?\UNC\server\share\"),
            (r"\\server\share\a", r"\\?\UNC\server\share\a"),
            (r"\\?\C:\a.", r"\\?\C:\a."),
        ] {
            assert_eq!(long(path).as_deref(), Some(expected), "{path}");
        }
    }

    #[test]
    fn unclear_paths_are_refused() {
        for path in ["", "a", r"\a", "C:", "C:a", r"\\.\COM1", "C:\\a\0b", r"C:\a\D:\b"] {
            assert_eq!(long(path), None, "{path:?}");
        }
    }
}
