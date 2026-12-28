//! Files and folders that are held open, so that nobody can put something else in their place.
//!
//! Work with admin rights must not trust a path: another program could swap a folder for a link while the user is
//! asked. Here each folder on the way is opened without following any link, and everything after that goes through
//! the open item and never through its path again. While an item is held, it and the folders above it keep their names.

use std::{
    ffi::{OsStr, c_void},
    fs::File,
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
};

use backend_core::items::ItemKind;
use windows::{
    Wdk::{
        Foundation::OBJECT_ATTRIBUTES,
        Storage::FileSystem::{
            FILE_CREATE, FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_FOR_BACKUP_INTENT,
            FILE_OPEN_REPARSE_POINT, FILE_RENAME_INFORMATION, FILE_SYNCHRONOUS_IO_NONALERT, FileRenameInformation,
            NTCREATEFILE_CREATE_DISPOSITION, NTCREATEFILE_CREATE_OPTIONS, NtCreateFile, NtSetInformationFile,
        },
    },
    Win32::{
        Foundation::{
            ERROR_REPARSE_POINT_ENCOUNTERED, GENERIC_READ, GENERIC_WRITE, HANDLE, NTSTATUS, OBJ_CASE_INSENSITIVE,
            OBJ_DONT_REPARSE, RtlNtStatusToDosError, UNICODE_STRING,
        },
        Storage::FileSystem::{
            CreateFileW, DELETE, FILE_ACCESS_RIGHTS, FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_ATTRIBUTE_NORMAL,
            FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
            FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX,
            FILE_DISPOSITION_INFO_EX_FLAGS, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
            FILE_SHARE_DELETE, FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES,
            FileDispositionInfo, FileDispositionInfoEx, GETFINALPATHNAMEBYHANDLE_FLAGS, GetDriveTypeW,
            GetFinalPathNameByHandleW, OPEN_EXISTING, READ_CONTROL, SYNCHRONIZE, SetFileInformationByHandle, WRITE_DAC,
            WRITE_OWNER,
        },
        System::{
            IO::IO_STATUS_BLOCK,
            WindowsProgramming::{DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE},
        },
    },
    core::{HSTRING, PWSTR},
};

/// An open file or folder. A link is opened itself, and never what is behind it.
pub struct Held(pub(super) File);

/// What an item is opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum For {
    /// Only to look. Others may still move or delete it.
    Looking,
    /// To list a folder or read a file.
    Reading,
    /// To copy a file. Nobody else may write to it meanwhile.
    Copying,
    /// The same, and to delete it afterwards.
    Moving,
    /// To put new items into a folder.
    Adding,
    /// To delete it or give it another name, and to read it.
    Removing,
    /// To read and change who may use it. With the right to restore files this works for every item.
    Rights,
    /// The same, and to list the folder.
    FolderRights,
}

impl For {
    fn access(self) -> FILE_ACCESS_RIGHTS {
        let look = FILE_READ_ATTRIBUTES | SYNCHRONIZE;
        match self {
            // This much Windows allows whoever may list the folder above.
            Self::Looking => FILE_READ_ATTRIBUTES,
            // For a folder this is the right to list it.
            Self::Reading => FILE_ACCESS_RIGHTS(GENERIC_READ.0) | SYNCHRONIZE,
            Self::Copying => FILE_ACCESS_RIGHTS(GENERIC_READ.0) | SYNCHRONIZE,
            Self::Moving => FILE_ACCESS_RIGHTS(GENERIC_READ.0) | SYNCHRONIZE | DELETE | FILE_WRITE_ATTRIBUTES,
            Self::Adding => look | FILE_LIST_DIRECTORY | FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY,
            Self::Removing => look | FILE_LIST_DIRECTORY | DELETE | FILE_WRITE_ATTRIBUTES,
            Self::Rights => look | READ_CONTROL | WRITE_DAC | WRITE_OWNER,
            Self::FolderRights => Self::Rights.access() | FILE_LIST_DIRECTORY,
        }
    }

    fn share(self) -> FILE_SHARE_MODE {
        let open = FILE_SHARE_READ | FILE_SHARE_WRITE;
        match self {
            Self::Looking => open | FILE_SHARE_DELETE,
            Self::Copying | Self::Moving => FILE_SHARE_READ,
            _ => open,
        }
    }
}

impl Held {
    /// Opens an item on a drive of this PC. A link anywhere above it is an error.
    pub fn open(path: &Path, what_for: For) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut parts = path.components();
        let letter = match parts.next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => char::from(letter),
                _ => return Err(io::ErrorKind::Unsupported.into()),
            },
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        let mut below = Vec::new();
        for part in parts {
            match part {
                Component::RootDir => {}
                Component::Normal(name) => {
                    if !below.is_empty() {
                        below.push(u16::from(b'\\'));
                    }
                    below.extend(one_name(name)?);
                }
                _ => return Err(io::ErrorKind::InvalidInput.into()),
            }
        }
        let drive = HSTRING::from(format!(r"{letter}:\"));
        // SAFETY: the text outlives the call.
        if !matches!(unsafe { GetDriveTypeW(&drive) }, DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        // SAFETY: the text outlives the call, and nobody else owns the new handle.
        let top = unsafe {
            let access = (FILE_READ_ATTRIBUTES | SYNCHRONIZE).0;
            let top = CreateFileW(&drive, access, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None)?;
            File::from_raw_handle(top.0)
        };
        open_below(&top, &below, what_for.access(), what_for.share(), FILE_OPEN, NTCREATEFILE_CREATE_OPTIONS(0))
    }

    /// Opens an item in this folder.
    pub fn child(&self, name: &OsStr, what_for: For) -> io::Result<Self> {
        let name = one_name(name)?;
        open_below(&self.0, &name, what_for.access(), what_for.share(), FILE_OPEN, NTCREATEFILE_CREATE_OPTIONS(0))
    }

    /// Makes an empty item in this folder and holds it. Never replaces.
    pub fn make(&self, name: &OsStr, kind: ItemKind) -> io::Result<Self> {
        let look = FILE_READ_ATTRIBUTES | SYNCHRONIZE;
        let (access, options) = match kind {
            ItemKind::Folder => (For::Adding.access(), FILE_DIRECTORY_FILE),
            ItemKind::File => (FILE_ACCESS_RIGHTS(GENERIC_WRITE.0) | look, FILE_NON_DIRECTORY_FILE),
        };
        let access = access | DELETE | FILE_WRITE_ATTRIBUTES;
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        open_below(&self.0, &one_name(name)?, access, share, FILE_CREATE, options)
    }

    /// Opens a second part of this file, such as the mark that it came from the internet. `name` is as Windows
    /// lists it, such as `:Zone.Identifier:$DATA`.
    pub fn part(&self, name: &[u16], make: bool) -> io::Result<File> {
        let (access, how) = if make { (GENERIC_WRITE, FILE_CREATE) } else { (GENERIC_READ, FILE_OPEN) };
        let access = FILE_ACCESS_RIGHTS(access.0) | SYNCHRONIZE;
        // We hold the file itself with the right to delete it, so this has to be allowed.
        let share = FILE_SHARE_READ | FILE_SHARE_DELETE;
        Ok(open_below(&self.0, name, access, share, how, FILE_NON_DIRECTORY_FILE)?.0)
    }

    pub fn file(&self) -> &File {
        &self.0
    }

    pub(crate) fn handle(&self) -> HANDLE {
        handle(&self.0)
    }

    /// Gives it another name or folder on the same drive. Never replaces. Needs [`For::Removing`].
    pub fn move_to(&self, folder: &Self, name: &OsStr) -> io::Result<()> {
        let name = one_name(name)?;
        let head = std::mem::offset_of!(FILE_RENAME_INFORMATION, FileName);
        // Numbers of eight bytes, because the structure holds a handle. Never smaller than the structure.
        let size = (head + size_of_val(name.as_slice())).max(size_of::<FILE_RENAME_INFORMATION>());
        let mut buffer = vec![0_u64; size.div_ceil(8)];
        let info: *mut FILE_RENAME_INFORMATION = buffer.as_mut_ptr().cast();
        let mut status = IO_STATUS_BLOCK::default();
        // SAFETY: `buffer` has room for the structure and the whole name behind it, and it outlives the call.
        // Zero in the first field means that nothing is replaced. Both items are open.
        let result = unsafe {
            (*info).RootDirectory = handle(&folder.0);
            (*info).FileNameLength = size_of_val(name.as_slice()) as u32;
            let to = buffer.as_mut_ptr().cast::<u8>().add(head).cast::<u16>();
            std::ptr::copy_nonoverlapping(name.as_ptr(), to, name.len());
            NtSetInformationFile(handle(&self.0), &mut status, info.cast(), size as u32, FileRenameInformation)
        };
        check(result)
    }

    /// Deletes it for good. A folder must be empty. A link goes, and what is behind it stays.
    /// Needs [`For::Removing`], or an item from [`Self::make`].
    pub fn delete(&self) -> io::Result<()> {
        let flags = FILE_DISPOSITION_FLAG_DELETE.0
            | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0
            | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE.0;
        let now = FILE_DISPOSITION_INFO_EX { Flags: FILE_DISPOSITION_INFO_EX_FLAGS(flags) };
        // SAFETY: the item is open, and each structure outlives its call and has the size we say.
        unsafe {
            let size = size_of_val(&now) as u32;
            SetFileInformationByHandle(handle(&self.0), FileDispositionInfoEx, (&raw const now).cast::<c_void>(), size)
                .or_else(|_| {
                    // Drives such as FAT32 only know the older way.
                    let later = FILE_DISPOSITION_INFO { DeleteFile: true };
                    let size = size_of_val(&later) as u32;
                    SetFileInformationByHandle(handle(&self.0), FileDispositionInfo, (&raw const later).cast(), size)
                })?;
        }
        Ok(())
    }

    /// Where it really is now, with long names.
    pub fn real_path(&self) -> io::Result<PathBuf> {
        let mut path = vec![0; 32_768];
        // SAFETY: the item is open, and Windows is given the real length of `path`.
        let length =
            unsafe { GetFinalPathNameByHandleW(handle(&self.0), &mut path, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) };
        match path.get(..length as usize) {
            Some(path) if !path.is_empty() => Ok(std::ffi::OsString::from_wide(path).into()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

/// Whether the error says that a link was in the way.
pub fn is_link_error(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_REPARSE_POINT_ENCOUNTERED.0.cast_signed())
}

pub(super) fn handle(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}

/// The letters of `name`, when it is only one name. With `:` in it, Windows would open a part of another file.
fn one_name(name: &OsStr) -> io::Result<Vec<u16>> {
    let name: Vec<u16> = name.encode_wide().collect();
    let bad = |unit: &u16| *unit == 0 || b"\\/:".map(u16::from).contains(unit);
    let dots = name.iter().all(|unit| *unit == u16::from(b'.')) && name.len() < 3;
    if dots || name.iter().any(bad) { Err(io::ErrorKind::InvalidInput.into()) } else { Ok(name) }
}

fn open_below(
    top: &File,
    name: &[u16],
    access: FILE_ACCESS_RIGHTS,
    share: FILE_SHARE_MODE,
    how: NTCREATEFILE_CREATE_DISPOSITION,
    options: NTCREATEFILE_CREATE_OPTIONS,
) -> io::Result<Held> {
    let bytes = u16::try_from(size_of_val(name)).map_err(|_| io::ErrorKind::InvalidFilename)?;
    let text = UNICODE_STRING { Length: bytes, MaximumLength: bytes, Buffer: PWSTR(name.as_ptr().cast_mut()) };
    let place = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: handle(top),
        ObjectName: &raw const text,
        // The second one makes Windows refuse every link on the way.
        Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
        ..Default::default()
    };
    let mut options = options | FILE_OPEN_REPARSE_POINT | FILE_OPEN_FOR_BACKUP_INTENT;
    if access.contains(SYNCHRONIZE) {
        options |= FILE_SYNCHRONOUS_IO_NONALERT;
    }
    let (mut opened, mut status) = (HANDLE::default(), IO_STATUS_BLOCK::default());
    // SAFETY: Windows only reads the name, all structures outlive the call, and nobody else owns the new handle.
    unsafe {
        check(NtCreateFile(
            &mut opened,
            access,
            &raw const place,
            &mut status,
            None,
            FILE_ATTRIBUTE_NORMAL,
            share,
            how,
            options,
            None,
            0,
        ))?;
        Ok(Held(File::from_raw_handle(opened.0)))
    }
}

fn check(status: NTSTATUS) -> io::Result<()> {
    if status.is_ok() {
        return Ok(());
    }
    // SAFETY: only looks up a number.
    Err(io::Error::from_raw_os_error(unsafe { RtlNtStatusToDosError(status) }.cast_signed()))
}

#[cfg(test)]
#[path = "../../tests/unit/folders/held.rs"]
mod tests;
