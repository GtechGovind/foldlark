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
    Storage::FileSystem::{
        BusType1394, BusTypeFileBackedVirtual, BusTypeMmc, BusTypeSd, BusTypeUsb, FILE_FLAG_BACKUP_SEMANTICS,
        STORAGE_BUS_TYPE,
    },
    System::{
        IO::DeviceIoControl,
        Ioctl::{
            IOCTL_STORAGE_GET_DEVICE_NUMBER, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
            STORAGE_DEVICE_DESCRIPTOR, STORAGE_DEVICE_NUMBER, STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
        },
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

/// Opens the top folder of a device without the right to read it.
pub fn open_folder_of(device: &str) -> io::Result<File> {
    let options = FILE_FLAG_BACKUP_SEMANTICS.0;
    OpenOptions::new().access_mode(0).share_mode(7).custom_flags(options).open(format!(r"{device}\"))
}

pub fn device_number(device: &File) -> io::Result<DeviceNumber> {
    let mut answer = STORAGE_DEVICE_NUMBER::default();
    ask(device, IOCTL_STORAGE_GET_DEVICE_NUMBER, None::<&()>, &mut answer)?;
    Ok(DeviceNumber { kind: answer.DeviceType, number: answer.DeviceNumber })
}

pub fn bus(device: &File) -> io::Result<STORAGE_BUS_TYPE> {
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut answer = STORAGE_DEVICE_DESCRIPTOR::default();
    ask(device, IOCTL_STORAGE_QUERY_PROPERTY, Some(&query), &mut answer)?;
    Ok(answer.BusType)
}

/// Whether it is made to be taken out, or is a mounted image.
pub fn is_removable_bus(bus: STORAGE_BUS_TYPE) -> bool {
    [BusTypeUsb, BusType1394, BusTypeSd, BusTypeMmc, BusTypeFileBackedVirtual].contains(&bus)
}

/// Sends a request without any data.
pub fn tell(device: &File, code: u32) -> io::Result<()> {
    // SAFETY: the handle is open and no memory is passed.
    unsafe { DeviceIoControl(HANDLE(device.as_raw_handle()), code, None, 0, None, 0, None, None) }.map_err(plain)
}

fn ask<Q, A>(device: &File, code: u32, question: Option<&Q>, answer: &mut A) -> io::Result<()> {
    let size = if question.is_some() { size_of::<Q>() as u32 } else { 0 };
    let question = question.map(|question| std::ptr::from_ref(question).cast::<c_void>());
    let mut written = 0;
    // SAFETY: both pointers are to values that outlive the call, with their sizes. The answers used here
    // are plain numbers, so every pattern of bits is one.
    unsafe {
        let answer = Some((std::ptr::from_mut(answer).cast::<c_void>(), size_of::<A>() as u32));
        let (pointer, room) = answer.unzip();
        DeviceIoControl(
            HANDLE(device.as_raw_handle()),
            code,
            question,
            size,
            pointer,
            room.unwrap_or_default(),
            Some(&raw mut written),
            None,
        )
        .map_err(plain)
    }
}

/// The error with its usual number, so that its kind can be told.
fn plain(error: windows::core::Error) -> io::Error {
    WIN32_ERROR::from_error(&error)
        .map_or_else(|| error.into(), |code| io::Error::from_raw_os_error(code.0.cast_signed()))
}
