//! The number that Windows gives every item, which stays the same when the item is renamed or moved on its drive.

use super::{FolderError, long_path};
use crate::drives;
use backend_core::{
    items::{ItemKind, ItemPath},
    organise::Identity,
};
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    mem::size_of,
    os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle},
    },
    path::Path,
};
use windows::Win32::{
    Foundation::HANDLE, Storage::FileSystem::*, System::SystemServices::FILE_SUPPORTS_OPEN_BY_FILE_ID,
};

/// Names longer than this are not looked at.
const LONGEST_PATH: usize = 32_768;

/// What an item is, told by the disk and not by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    pub kind: ItemKind,
    /// `None` on drives that number their items anew all the time, such as FAT.
    pub identity: Option<Identity>,
    /// Names that lead to the same content. Two or more are hard links.
    pub names: u32,
}

/// Asks about the item at `path` itself, not about what a link leads to. Nothing is read or downloaded.
pub fn identify(path: &Path) -> Result<Known, FolderError> {
    drives::hide_no_disk_window();
    let file = open_closed(&long_path(path)?)?;
    let data = file.metadata()?;
    let kind = if data.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0 { ItemKind::Folder } else { ItemKind::File };
    let mut standard = FILE_STANDARD_INFO::default();
    ask(&file, FileStandardInfo, &mut standard)?;
    let identity = if keeps_numbers(&file) { number_of(&file) } else { None };
    Ok(Known { kind, identity, names: standard.NumberOfLinks.max(1) })
}

/// Where an item is that is not at its old place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Whereabouts {
    At(ItemPath),
    InRecycleBin,
    /// Deleted, on another drive, or this drive does not number its items.
    Unknown,
}

/// Looks for the item with this number on the drive that `path` is on.
pub fn find_by_identity(identity: Identity, path: &Path) -> Whereabouts {
    let Some(found) = path_of(identity, path) else { return Whereabouts::Unknown };
    let is_in_bin = found.iter().any(|part| part.eq_ignore_ascii_case("$Recycle.Bin"));
    if is_in_bin { Whereabouts::InRecycleBin } else { Whereabouts::At(found) }
}

fn path_of(identity: Identity, path: &Path) -> Option<ItemPath> {
    drives::hide_no_disk_window();
    let root = open_closed(&long_path(path.ancestors().last()?).ok()?).ok()?;
    if !keeps_numbers(&root) || number_of(&root)?.volume != identity.volume {
        return None;
    }
    let wanted = FILE_ID_DESCRIPTOR {
        dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
        Type: ExtendedFileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 { ExtendedFileId: FILE_ID_128 { Identifier: identity.number } },
    };
    // SAFETY: the root is open, and the description lives until the call returns.
    let found = unsafe {
        OpenFileById(
            HANDLE(root.as_raw_handle()),
            &wanted,
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
        )
    };
    // SAFETY: the handle is new and valid, and nobody else closes it.
    let file = unsafe { File::from_raw_handle(found.ok()?.0) };
    let mut name = vec![0_u16; LONGEST_PATH];
    // SAFETY: the file is open, and the name goes into a buffer we own.
    let length = unsafe { GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut name, FILE_NAME_NORMALIZED) };
    let found = OsString::from_wide(name.get(..length as usize).filter(|name| !name.is_empty())?);
    Some(plain(ItemPath::from(found), path))
}

/// Opens the item only to ask about it, so nobody is kept from using it.
fn open_closed(path: &Path) -> Result<File, FolderError> {
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    Ok(OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES.0).custom_flags(flags.0).open(path)?)
}

/// Takes away the `\\?\` that Windows puts in front, unless `like` has it too.
fn plain(found: ItemPath, like: &Path) -> ItemPath {
    let has_mark = |path: &Path| path.as_os_str().as_encoded_bytes().starts_with(br"\\?\");
    match found.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if !has_mark(like) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}").into(),
            None => rest.into(),
        },
        _ => found,
    }
}

fn number_of(file: &File) -> Option<Identity> {
    let mut info = FILE_ID_INFO::default();
    ask(file, FileIdInfo, &mut info).ok()?;
    Some(Identity { volume: info.VolumeSerialNumber, number: info.FileId.Identifier })
}

/// Whether the drive keeps a number for an item as long as the item exists.
fn keeps_numbers(file: &File) -> bool {
    let mut flags = 0;
    // SAFETY: the handle is open, and `flags` lives until the call returns.
    let asked = unsafe {
        GetVolumeInformationByHandleW(HANDLE(file.as_raw_handle()), None, None, None, Some(&mut flags), None)
    };
    asked.is_ok() && flags & FILE_SUPPORTS_OPEN_BY_FILE_ID != 0
}

/// `T` is the structure that `class` fills.
fn ask<T>(file: &File, class: FILE_INFO_BY_HANDLE_CLASS, answer: &mut T) -> Result<(), FolderError> {
    // SAFETY: the pointer and the size describe `answer`, which is the plain structure of this class.
    let asked = unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            class,
            std::ptr::from_mut(answer).cast(),
            size_of::<T>() as u32,
        )
    };
    Ok(asked?)
}

#[cfg(test)]
#[path = "../../tests/unit/folders/identity.rs"]
mod tests;
