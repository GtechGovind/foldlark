//! Which drive a path is on, and how much work it can do at once.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Foundation::CloseHandle,
        Storage::FileSystem::{
            CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW,
            GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW, OPEN_EXISTING,
        },
        System::{
            IO::DeviceIoControl,
            Ioctl::{
                DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
                STORAGE_PROPERTY_QUERY, StorageDeviceSeekPenaltyProperty,
            },
            SystemServices::FILE_SUPPORTS_BLOCK_REFCOUNTING,
            WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE},
        },
    },
    core::HSTRING,
};

use crate::folders::long_path;

/// The drive that a path is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkDrive {
    /// The same for every path on it, also through a folder that leads to another drive.
    pub root: PathBuf,
    pub speed: Speed,
    /// What its file system knows, as the `FILE_SUPPORTS_…` numbers of Windows.
    pub can: u32,
    /// More does not fit in one file, whatever the room.
    pub largest_file: u64,
}

impl WorkDrive {
    /// A copy on the same drive takes no room and no time, as on a Dev Drive.
    pub fn clones(&self) -> bool {
        self.can & FILE_SUPPORTS_BLOCK_REFCOUNTING != 0
    }
}

/// How a drive likes its work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    /// No moving parts: many files at once are faster.
    Fast,
    /// Every file is a journey over the network. A few at once fill the waiting time.
    Far,
    /// A turning disk or a USB stick. Two things at once are slower than one after the other.
    Slow,
}

/// The drive of `path`, which need not be there yet. `None` when there is no such drive.
pub fn work_drive(path: &Path) -> Option<WorkDrive> {
    let path = long_path(path).ok()?;
    let mut root = vec![0_u16; path.as_os_str().len() + 2];
    // SAFETY: both texts live through the call, and Windows gets the size of `root`.
    unsafe { GetVolumePathNameW(&HSTRING::from(path.as_path()), &mut root).ok()? };
    let end = root.iter().position(|unit| *unit == 0)?;
    let root = HSTRING::from_wide(&root[..end]);
    // SAFETY: the text lives through the call.
    let speed = match unsafe { GetDriveTypeW(&root) } {
        DRIVE_REMOTE => Speed::Far,
        DRIVE_FIXED if !must_seek(&root) => Speed::Fast,
        _ => Speed::Slow,
    };
    let (mut can, mut system) = (0, [0_u16; 32]);
    // SAFETY: both texts and the number live through the call.
    let known = unsafe { GetVolumeInformationW(&root, None, None, None, Some(&raw mut can), Some(&mut system)) };
    let can = if known.is_ok() { can } else { 0 };
    let system = String::from_utf16_lossy(&system);
    let largest_file = if system.trim_end_matches('\0') == "FAT32" { u64::from(u32::MAX) } else { u64::MAX };
    let root = root.to_string_lossy();
    let name = root.trim_start_matches(r"\\?\UNC\").trim_start_matches(r"\\?\").to_uppercase();
    Some(WorkDrive { root: name.into(), speed, can, largest_file })
}

/// Whether the drive has a head that moves. Yes when it does not say.
fn must_seek(root: &HSTRING) -> bool {
    let mut volume = [0_u16; 64];
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut answer = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut length = 0;
    // SAFETY: all texts, numbers and structures live through the calls with their real sizes. The drive is
    // opened without any right to read or write, and closed again.
    let asked = unsafe {
        GetVolumeNameForVolumeMountPointW(root, &mut volume).and_then(|()| {
            let name = String::from_utf16_lossy(&volume);
            let name = HSTRING::from(name.trim_end_matches('\0').trim_end_matches('\\'));
            let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
            let drive = CreateFileW(&name, 0, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)?;
            let asked = DeviceIoControl(
                drive,
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some(std::ptr::from_ref(&query).cast()),
                size_of_val(&query) as u32,
                Some(std::ptr::from_mut(&mut answer).cast()),
                size_of_val(&answer) as u32,
                Some(&raw mut length),
                None,
            );
            let _ = CloseHandle(drive);
            asked
        })
    };
    asked.is_err() || answer.IncursSeekPenalty
}

#[cfg(test)]
#[path = "../../tests/unit/drives/speed.rs"]
mod tests;
