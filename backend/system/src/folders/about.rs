//! What Windows knows about one file or folder without reading its content.

use std::{
    ffi::c_void,
    fs::{self, File, OpenOptions},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    time::SystemTime,
};

use windows::{
    Win32::{
        Foundation::{self as win32, HANDLE},
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, COMPRESSION_FORMAT_DEFAULT, COMPRESSION_FORMAT_NONE, DecryptFileW,
            EncryptFileW, FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_HIDDEN,
            FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SPARSE_FILE, FILE_ATTRIBUTE_SYSTEM,
            FILE_ATTRIBUTE_TAG_INFO, FILE_COMPRESSION_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_FLAGS_AND_ATTRIBUTES, FILE_INFO_BY_HANDLE_CLASS, FILE_READ_ATTRIBUTES, FILE_STANDARD_INFO,
            FileAttributeTagInfo, FileCompressionInfo, FileStandardInfo, GetFileInformationByHandle,
            GetFileInformationByHandleEx, SetFileAttributesW,
        },
        System::{
            IO::DeviceIoControl,
            Ioctl::FSCTL_SET_COMPRESSION,
            SystemServices::{IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_SYMLINK},
        },
    },
    core::HSTRING,
};

use super::{FolderError, is_only_in_cloud, long_path};
use crate::operations::OperationError;

/// One file or folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub is_folder: bool,
    pub size: u64,
    /// The room it takes on the drive. For a folder only its own.
    pub on_disk: u64,
    pub made: Option<SystemTime>,
    pub changed: Option<SystemTime>,
    pub opened: Option<SystemTime>,
    pub is_read_only: bool,
    pub is_hidden: bool,
    /// Windows needs it.
    pub is_system: bool,
    pub is_compressed: bool,
    pub is_encrypted: bool,
    /// Its empty parts take no room.
    pub is_sparse: bool,
    pub is_only_in_cloud: bool,
    /// It only leads to something else.
    pub link: Option<(LinkKind, PathBuf)>,
    /// How many names this one file has.
    pub names: u32,
}

/// The ways one place can lead to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Symbolic,
    /// A folder that shows another folder.
    Junction,
}

/// Looks at the item itself, not at what it leads to. Nothing is downloaded.
pub fn about(path: &Path) -> Result<About, FolderError> {
    let file = open(path, FILE_READ_ATTRIBUTES.0)?;
    let data = file.metadata()?;
    let has = |attribute: FILE_FLAGS_AND_ATTRIBUTES| data.file_attributes() & attribute.0 != 0;
    let mut facts = BY_HANDLE_FILE_INFORMATION::default();
    let mut room = FILE_STANDARD_INFO::default();
    // SAFETY: the file is open, and `facts` outlives the call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut facts) }?;
    ask(&file, FileStandardInfo, &mut room)?;
    let mut on_disk = room.AllocationSize;
    if has(FILE_ATTRIBUTE_COMPRESSED) || has(FILE_ATTRIBUTE_SPARSE_FILE) {
        let mut smaller = FILE_COMPRESSION_INFO::default();
        if ask(&file, FileCompressionInfo, &mut smaller).is_ok() {
            on_disk = smaller.CompressedFileSize;
        }
    }
    Ok(About {
        is_folder: data.is_dir(),
        size: if data.is_dir() { 0 } else { data.len() },
        on_disk: on_disk.unsigned_abs(),
        made: data.created().ok(),
        changed: data.modified().ok(),
        opened: data.accessed().ok(),
        is_read_only: has(FILE_ATTRIBUTE_READONLY),
        is_hidden: has(FILE_ATTRIBUTE_HIDDEN),
        is_system: has(FILE_ATTRIBUTE_SYSTEM),
        is_compressed: has(FILE_ATTRIBUTE_COMPRESSED),
        is_encrypted: has(FILE_ATTRIBUTE_ENCRYPTED),
        is_sparse: has(FILE_ATTRIBUTE_SPARSE_FILE),
        is_only_in_cloud: is_only_in_cloud(data.file_attributes()),
        link: link(path, &file),
        names: facts.nNumberOfLinks,
    })
}

fn link(path: &Path, file: &File) -> Option<(LinkKind, PathBuf)> {
    let mut mark = FILE_ATTRIBUTE_TAG_INFO::default();
    ask(file, FileAttributeTagInfo, &mut mark).ok()?;
    let kind = match mark.ReparseTag {
        IO_REPARSE_TAG_SYMLINK => LinkKind::Symbolic,
        IO_REPARSE_TAG_MOUNT_POINT => LinkKind::Junction,
        // Cloud files and others carry marks too.
        _ => return None,
    };
    Some((kind, fs::read_link(long_path(path).ok()?).ok()?))
}

/// Asks Windows for one block of facts.
fn ask<T>(file: &File, what: FILE_INFO_BY_HANDLE_CLASS, to: &mut T) -> windows::core::Result<()> {
    let to: *mut T = to;
    // SAFETY: the file is open, and Windows writes at most the size of `T`, which the caller matched to `what`.
    unsafe {
        GetFileInformationByHandleEx(HANDLE(file.as_raw_handle()), what, to.cast::<c_void>(), size_of::<T>() as u32)
    }
}

fn open(path: &Path, access: u32) -> Result<File, FolderError> {
    let path = long_path(path)?;
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    Ok(OpenOptions::new().access_mode(access).custom_flags(flags.0).open(path)?)
}

/// Whether the item has this attribute.
pub(crate) fn attribute(path: &Path, attribute: FILE_FLAGS_AND_ATTRIBUTES) -> Result<bool, OperationError> {
    Ok(attributes(path)? & attribute.0 != 0)
}

/// Turns read-only or hidden on or off. The other attributes stay.
pub(crate) fn set_attribute(
    path: &Path,
    attribute: FILE_FLAGS_AND_ATTRIBUTES,
    is_on: bool,
) -> Result<(), OperationError> {
    let before = attributes(path)?;
    let after = if is_on { before | attribute.0 } else { before & !attribute.0 };
    // Nothing at all would mean "leave it as it is".
    let after = if after == 0 { FILE_ATTRIBUTE_NORMAL } else { FILE_FLAGS_AND_ATTRIBUTES(after) };
    // SAFETY: the text lives through the call.
    Ok(unsafe { SetFileAttributesW(&HSTRING::from(exact(path)?.as_path()), after) }?)
}

/// Lets Windows keep the item smaller. A folder only decides about new files in it.
pub(crate) fn set_compressed(path: &Path, is_on: bool) -> Result<(), OperationError> {
    const READ_AND_WRITE: u32 = 0xC000_0000;
    let format = if is_on { COMPRESSION_FORMAT_DEFAULT } else { COMPRESSION_FORMAT_NONE };
    let changed = fs::symlink_metadata(exact(path)?)?.modified()?;
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let file = OpenOptions::new().access_mode(READ_AND_WRITE).custom_flags(flags.0).open(exact(path)?)?;
    let mut given = 0;
    // SAFETY: the file is open, and the two bytes and the counter live through the call.
    let done = unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            FSCTL_SET_COMPRESSION,
            Some((&raw const format.0).cast()),
            size_of_val(&format.0) as u32,
            None,
            0,
            Some(&mut given),
            None,
        )
    };
    done.map_err(reason)?;
    // The content is the same, so the date stays too. A folder keeps the new one when this fails.
    let _ = file.set_modified(changed);
    Ok(())
}

/// Lets Windows encrypt the item for this user. A folder only decides about new files in it.
pub(crate) fn set_encrypted(path: &Path, is_on: bool) -> Result<(), OperationError> {
    let path = HSTRING::from(exact(path)?.as_path());
    // SAFETY: the text lives through the call.
    unsafe { if is_on { EncryptFileW(&path) } else { DecryptFileW(&path, None) } }.map_err(reason)
}

/// Windows Home and drives such as USB sticks cannot do it.
fn reason(error: windows::core::Error) -> OperationError {
    let cannot = [
        win32::ERROR_INVALID_FUNCTION,
        win32::ERROR_NOT_SUPPORTED,
        win32::ERROR_COMPRESSION_DISABLED,
        win32::ERROR_EFS_DISABLED,
        win32::ERROR_NO_EFS,
        win32::ERROR_VOLUME_NOT_SUPPORT_EFS,
        win32::ERROR_EFS_VERSION_NOT_SUPPORT,
    ];
    if cannot.iter().any(|code| code.to_hresult() == error.code()) {
        OperationError::NotSupported
    } else {
        error.into()
    }
}

fn attributes(path: &Path) -> Result<u32, OperationError> {
    Ok(fs::symlink_metadata(exact(path)?)?.file_attributes())
}

fn exact(path: &Path) -> Result<PathBuf, OperationError> {
    long_path(path).map_err(|_| OperationError::BadName)
}

#[cfg(test)]
#[path = "../../tests/unit/folders/about.rs"]
mod tests;
