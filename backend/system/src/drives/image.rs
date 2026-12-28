//! Shows the inside of a disc or disk image as a drive.

use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};

use backend_core::logs::{Job, events};
use windows::{
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_FILE_CORRUPT, ERROR_FILE_NOT_FOUND, ERROR_PRIVILEGE_NOT_HELD,
            ERROR_SHARING_VIOLATION, ERROR_SUCCESS, ERROR_VHD_INVALID_TYPE, ERROR_VIRTDISK_DISK_ALREADY_OWNED, HANDLE,
            WIN32_ERROR,
        },
        Storage::Vhd::{
            ATTACH_VIRTUAL_DISK_FLAG, ATTACH_VIRTUAL_DISK_FLAG_PERMANENT_LIFETIME, ATTACH_VIRTUAL_DISK_FLAG_READ_ONLY,
            AttachVirtualDisk, GetVirtualDiskPhysicalPath, OPEN_VIRTUAL_DISK_FLAG_NONE, OpenVirtualDisk,
            VIRTUAL_DISK_ACCESS_ATTACH_RO, VIRTUAL_DISK_ACCESS_ATTACH_RW, VIRTUAL_DISK_ACCESS_GET_INFO,
            VIRTUAL_DISK_ACCESS_READ, VIRTUAL_STORAGE_TYPE, VIRTUAL_STORAGE_TYPE_DEVICE_ISO,
            VIRTUAL_STORAGE_TYPE_DEVICE_UNKNOWN, VIRTUAL_STORAGE_TYPE_VENDOR_MICROSOFT,
        },
        UI::Shell::{ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_PROGID, AssocQueryStringW},
    },
    core::{GUID, HSTRING, PCWSTR, PWSTR},
};

use super::{
    device::{DeviceNumber, device_name, device_number, open_device},
    letters,
};

/// Windows gives the new drive its letter a moment later.
const LETTER_LIMIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountError {
    /// Disk images need an administrator. Windows' own command asks for one.
    NeedsAdmin,
    /// Another program has the file open.
    InUse,
    NotFound,
    /// It is damaged, or no image at all.
    Damaged,
    /// It is mounted, but Windows gave it no letter.
    NoLetter,
    Other,
}

impl MountError {
    /// A short fixed reason for logs and messages.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NeedsAdmin => "needs_admin",
            Self::InUse => "in_use",
            Self::NotFound => "not_found",
            Self::Damaged => "damaged",
            Self::NoLetter => "no_letter",
            Self::Other => "other",
        }
    }

    fn of(code: WIN32_ERROR) -> Self {
        match code {
            ERROR_ACCESS_DENIED | ERROR_PRIVILEGE_NOT_HELD => Self::NeedsAdmin,
            ERROR_SHARING_VIOLATION => Self::InUse,
            ERROR_FILE_NOT_FOUND => Self::NotFound,
            ERROR_FILE_CORRUPT | ERROR_VHD_INVALID_TYPE => Self::Damaged,
            _ => Self::Other,
        }
    }
}

/// Whether Windows can show the inside of this file as a drive.
pub fn is_image(file: &Path) -> bool {
    file.extension().is_some_and(|ending| ["iso", "vhd", "vhdx"].iter().any(|own| ending.eq_ignore_ascii_case(own)))
}

/// Whether a double-click on this file mounts it. False when the user opens such files with another program.
pub fn opens_as_drive(file: &Path) -> bool {
    let Some(ending) = file.extension() else { return false };
    let (ending, mut name) = (HSTRING::from(format!(".{}", ending.to_string_lossy())), [0; 128]);
    let mut length = name.len() as u32;
    // SAFETY: the buffer is as long as said, and the texts live through the call.
    let found = unsafe {
        let place = Some(PWSTR(name.as_mut_ptr()));
        AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_PROGID, &ending, PCWSTR::null(), place, &mut length)
    };
    // The names of Windows for these files, in every language.
    found.is_ok() && is_image(file) && super::text(&name).starts_with("Windows.")
}

/// Mounts the image and returns its new drive. One that is mounted already gives its drive again.
/// Logs `drive.mount`, so the caller must not.
pub fn mount(image: &Path) -> Result<PathBuf, MountError> {
    let job = Job::start(events::DRIVE_MOUNT);
    let result = attach(image, false).and_then(|device| find_letter(&device));
    match &result {
        Ok(_) => job.done(None),
        Err(error) => job.failed(error.code()),
    }
    result
}

/// Returns the name of the new device. `hidden` gives it no letter, so nobody notices it.
pub(super) fn attach(image: &Path, hidden: bool) -> Result<String, MountError> {
    let is_disc = image.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("iso"));
    let kind = match is_disc {
        true => (VIRTUAL_STORAGE_TYPE_DEVICE_ISO, VIRTUAL_STORAGE_TYPE_VENDOR_MICROSOFT),
        // Windows looks into the file.
        false => (VIRTUAL_STORAGE_TYPE_DEVICE_UNKNOWN, GUID::zeroed()),
    };
    let kind = VIRTUAL_STORAGE_TYPE { DeviceId: kind.0, VendorId: kind.1 };
    let access = VIRTUAL_DISK_ACCESS_GET_INFO
        | if is_disc {
            VIRTUAL_DISK_ACCESS_READ | VIRTUAL_DISK_ACCESS_ATTACH_RO
        } else {
            VIRTUAL_DISK_ACCESS_ATTACH_RW
        };
    let mut flags = ATTACH_VIRTUAL_DISK_FLAG_PERMANENT_LIFETIME;
    if is_disc {
        flags |= ATTACH_VIRTUAL_DISK_FLAG_READ_ONLY;
    }
    if hidden {
        flags |= windows::Win32::Storage::Vhd::ATTACH_VIRTUAL_DISK_FLAG_NO_DRIVE_LETTER;
    }
    let path = HSTRING::from(image);
    let mut disk = HANDLE(null_mut());
    // SAFETY: all values outlive the call.
    let opened =
        unsafe { OpenVirtualDisk(&raw const kind, &path, access, OPEN_VIRTUAL_DISK_FLAG_NONE, None, &raw mut disk) };
    succeeded(opened)?;
    // SAFETY: the handle was just opened and has no other owner.
    let disk = unsafe { OwnedHandle::from_raw_handle(disk.0) };
    let disk = HANDLE(disk.as_raw_handle());
    attach_open(disk, flags)?;
    let mut name = [0_u16; 260];
    let mut size = size_of_val(&name) as u32;
    // SAFETY: the buffer is as long as said, in bytes.
    succeeded(unsafe { GetVirtualDiskPhysicalPath(disk, &raw mut size, PWSTR(name.as_mut_ptr())) })?;
    Ok(super::text(&name))
}

fn attach_open(disk: HANDLE, flags: ATTACH_VIRTUAL_DISK_FLAG) -> Result<(), MountError> {
    // SAFETY: the handle is open and nothing else is passed.
    match unsafe { AttachVirtualDisk(disk, None, flags, 0, None, None) } {
        // Mounted before, so it has a drive.
        ERROR_VIRTDISK_DISK_ALREADY_OWNED | ERROR_SHARING_VIOLATION => Ok(()),
        code => succeeded(code),
    }
}

pub(super) fn succeeded(code: WIN32_ERROR) -> Result<(), MountError> {
    if code == ERROR_SUCCESS { Ok(()) } else { Err(MountError::of(code)) }
}

/// Looks for the letter whose drive is on this device.
fn find_letter(device: &str) -> Result<PathBuf, MountError> {
    let number = |name: &str| open_device(name, 0).and_then(|device| device_number(&device)).ok();
    let Some(wanted): Option<DeviceNumber> = number(device) else { return Err(MountError::NoLetter) };
    let started = Instant::now();
    while started.elapsed() < LETTER_LIMIT {
        for letter in (b'A'..=b'Z').filter(|letter| letters() & super::bit(*letter) != 0) {
            let root = PathBuf::from(format!(r"{}:\", char::from(letter)));
            if number(&device_name(&root)) == Some(wanted) {
                return Ok(root);
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(MountError::NoLetter)
}
