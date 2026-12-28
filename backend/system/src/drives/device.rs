//! The device behind a drive letter: its number, how it is connected and whether it can be taken out.

use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};

use windows::Win32::{
    Foundation::{HANDLE, WIN32_ERROR},
    System::{
        IO::DeviceIoControl,
        Ioctl::{IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER},
    },
};

/// Which device of Windows it is. The same for all drives on one disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceNumber {
    pub kind: u32,
    pub number: u32,
}

/// `\\.\E:` for `E:\`. Other device names stay as they are.
pub fn device_name(root: &Path) -> String {
    let root = root.to_string_lossy();
    let root = root.trim_end_matches('\\');
    if root.starts_with('\\') { root.to_owned() } else { format!(r"\\.\{root}") }
}

/// Opens the device itself. With `access` 0 it only answers questions, which needs no rights and wakes no disk.
pub fn open_device(name: &str, access: u32) -> io::Result<File> {
    // Reading, writing and deleting by others goes on.
    OpenOptions::new().access_mode(access).share_mode(7).open(name)
}

pub fn device_number(device: &File) -> io::Result<DeviceNumber> {
    let mut answer = STORAGE_DEVICE_NUMBER::default();
    let (size, mut written) = (size_of_val(&answer) as u32, 0);
    let place = std::ptr::from_mut(&mut answer).cast::<c_void>();
    // SAFETY: the answer is plain numbers and outlives the call, with its size.
    unsafe {
        let device = HANDLE(device.as_raw_handle());
        let code = IOCTL_STORAGE_GET_DEVICE_NUMBER;
        DeviceIoControl(device, code, None, 0, Some(place), size, Some(&raw mut written), None).map_err(plain)?;
    }
    Ok(DeviceNumber { kind: answer.DeviceType, number: answer.DeviceNumber })
}

/// The error with its usual number, so that its kind can be told.
fn plain(error: windows::core::Error) -> io::Error {
    WIN32_ERROR::from_error(&error)
        .map_or_else(|| error.into(), |code| io::Error::from_raw_os_error(code.0.cast_signed()))
}
