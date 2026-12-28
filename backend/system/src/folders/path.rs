//! Opens any folder Windows can hold: long paths, trailing dots and reserved names.

use super::{FolderError, error::just_now};
use crate::drives;
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
    },
    path::{Component, Path, PathBuf, Prefix},
};
use windows::{
    Win32::{
        Storage::FileSystem::{
            FILE_ATTRIBUTE_HIDDEN, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAGS_AND_ATTRIBUTES, FILE_LIST_DIRECTORY,
            GetLongPathNameW, SetFileAttributesW,
        },
        System::Environment::ExpandEnvironmentStringsW,
    },
    core::HSTRING,
};

/// Puts in what stands between two `%`, as in `%APPDATA%\Notes`.
pub fn expand(text: &str) -> String {
    let (text, mut room) = (HSTRING::from(text), vec![0; 32 * 1024]);
    // SAFETY: the text ends with a zero, and the buffer is passed with its length.
    let length = unsafe { ExpandEnvironmentStringsW(&text, Some(&mut room)) } as usize;
    if length == 0 || length > room.len() { text.to_string() } else { String::from_utf16_lossy(&room[..length - 1]) }
}

/// The path with long names in place of old short ones such as `PROGRA~1`. `None` when nothing is there.
pub fn long_names(path: &Path) -> Option<PathBuf> {
    let mut long = vec![0; 32_768];
    // SAFETY: the text lives through the call, and Windows gets the size of `long`.
    let length = unsafe { GetLongPathNameW(&HSTRING::from(path), Some(&mut long)) } as usize;
    // Zero means that it failed. More than the size cannot happen: no path is longer.
    long.get(..length).filter(|name| !name.is_empty()).map(|name| OsString::from_wide(name).into())
}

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

/// Shows `folder` only to those who want to see hidden files.
pub fn hide(folder: &Path) -> Result<(), FolderError> {
    let folder = HSTRING::from(long_path(folder)?.as_path());
    // SAFETY: the path lives through the call.
    Ok(unsafe { SetFileAttributesW(&folder, FILE_ATTRIBUTE_HIDDEN) }?)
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
    opened.map_err(|error| match just_now(error.into()) {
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
#[path = "../../tests/unit/folders/path.rs"]
mod tests;
