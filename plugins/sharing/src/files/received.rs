//! Saves what comes in. A file has its name only once it is whole.

use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
};

use backend_core::{
    items::ItemKind,
    operations::{names::keep_both_name, received::received_name},
};
use backend_system::folders::long_path;
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, ERROR_DISK_FULL, ERROR_FILE_EXISTS, GENERIC_WRITE, HANDLE},
        Storage::FileSystem::{
            DELETE, FILE_DISPOSITION_INFO, FileDispositionInfo, GetDiskFreeSpaceExW, MOVEFILE_WRITE_THROUGH,
            MoveFileExW, SetFileInformationByHandle,
        },
    },
    core::{HSTRING, PCWSTR},
};

use super::Code;

/// Kept free for everything else on the drive.
const SPARE: u64 = 64 * 1024 * 1024;
/// Tells Windows that the file is from somewhere else, so that it warns before running a program.
const FROM_OUTSIDE: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\n";

/// Whether `size` bytes fit on the drive of `folder`.
pub fn has_room(folder: &Path, size: u64) -> bool {
    let mut free = 0;
    // SAFETY: the path ends with a zero and `free` lives during the call.
    let asked = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), None, None) };
    // A drive that does not say is tried.
    asked.is_err() || size.checked_add(SPARE).is_some_and(|size| size <= free)
}

/// A file of which not everything has arrived. Windows removes it when it is dropped, and also when the whole
/// program is ended.
pub struct Unfinished {
    file: File,
    path: PathBuf,
    /// As the user knows it.
    folder: PathBuf,
    name: String,
    left: u64,
}

impl Unfinished {
    /// `sent` is the name the other device gave it.
    pub fn begin(folder: &Path, sent: &str, size: u64) -> Result<Self, Code> {
        fs::create_dir_all(folder).map_err(code)?;
        let long = long_path(folder).map_err(|_| "folder_missing")?;
        let name = received_name(sent);
        let mut number = 0;
        let (file, path) = loop {
            let path = long.join(if number == 0 { format!("{name}.part") } else { format!("{name}.{number}.part") });
            let mut options = OpenOptions::new();
            options.write(true).create_new(true).access_mode(GENERIC_WRITE.0 | DELETE.0);
            match options.open(&path) {
                Ok(file) => break (file, path),
                // One that is being removed says that access is denied.
                Err(error) if is_taken(&error) || error.kind() == io::ErrorKind::PermissionDenied && number < 100 => {
                    number += 1;
                }
                Err(error) => return Err(code(error)),
            }
        };
        remove_when_closed(&file, true).map_err(code)?;
        // Says now that the drive is full, and not at the end.
        file.set_len(size).map_err(code)?;
        Ok(Self { file, path, folder: folder.into(), name, left: size })
    }

    /// Fails when more comes than was promised.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Code> {
        self.left = self.left.checked_sub(bytes.len() as u64).ok_or("damaged")?;
        self.file.write_all(bytes).map_err(code)
    }

    pub fn left(&self) -> u64 {
        self.left
    }

    /// Gives the file its name, or the next free one. Nothing is ever replaced.
    pub fn finish(self) -> Result<PathBuf, Code> {
        if self.left > 0 {
            return Err("damaged");
        }
        let Self { file, path, folder, name, .. } = self;
        remove_when_closed(&file, false).map_err(code)?;
        drop(file);
        let mut mark = OsString::from(&path);
        mark.push(":Zone.Identifier");
        // Drives of cameras and old USB sticks have no place for this.
        let _ = fs::write(mark, FROM_OUTSIDE);
        let mut free = name.clone();
        loop {
            match move_file(&path, &path.with_file_name(&free)) {
                Ok(()) => return Ok(folder.join(free)),
                Err(error) if is_taken(&error) => {
                    let taken = |name: &str| fs::symlink_metadata(path.with_file_name(name)).is_ok();
                    free = keep_both_name(&name, ItemKind::File, &taken);
                }
                Err(error) => {
                    // It has no use without its name.
                    let _ = fs::remove_file(&path);
                    return Err(code(error));
                }
            }
        }
    }
}

fn is_taken(error: &io::Error) -> bool {
    let taken = [ERROR_ALREADY_EXISTS.0, ERROR_FILE_EXISTS.0];
    error.raw_os_error().is_some_and(|number| taken.contains(&(number as u32)))
}

/// Windows then removes the file when its last handle closes, whatever the reason.
fn remove_when_closed(file: &File, remove: bool) -> io::Result<()> {
    let wish = FILE_DISPOSITION_INFO { DeleteFile: remove };
    // SAFETY: the handle is open with the right to delete, and `wish` has the size we say.
    let set = unsafe {
        let size = size_of_val(&wish) as u32;
        SetFileInformationByHandle(HANDLE(file.as_raw_handle()), FileDispositionInfo, (&raw const wish).cast(), size)
    };
    Ok(set?)
}

/// Fails when `to` exists.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    let wide = |path: &Path| path.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both texts end with a zero and live during the call.
    let moved = unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr()), MOVEFILE_WRITE_THROUGH) };
    moved.map_err(|error| io::Error::from_raw_os_error((error.code().0 & 0xFFFF) as i32))
}

fn code(error: io::Error) -> Code {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "folder_locked",
        io::ErrorKind::NotFound => "folder_missing",
        _ if error.raw_os_error() == Some(ERROR_DISK_FULL.0 as i32) => "disk_full",
        _ => "write_failed",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/files/received.rs"]
mod tests;
