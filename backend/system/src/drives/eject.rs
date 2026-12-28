//! Takes a drive out: a USB drive, a card, a disc or a mounted image.

use std::{fs::File, io, path::Path, thread, time::Duration};

use backend_core::logs::{Job, events};
use windows::{
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            CM_DEVCAP_REMOVABLE, CM_DRP_CAPABILITIES, CM_Get_DevNode_Registry_PropertyW, CM_Get_Parent,
            CM_Request_Device_EjectW, CR_ACCESS_DENIED, CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
            PNP_VETO_TYPE, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
            SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
            SetupDiGetDeviceInterfaceDetailW,
        },
        Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, GENERIC_READ},
        Storage::FileSystem::{BusTypeFileBackedVirtual, FILE_DEVICE_CD_ROM, FILE_DEVICE_DVD},
        System::Ioctl::{FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_EJECT_MEDIA},
    },
    core::PCWSTR,
};

use super::{
    blockers::blockers,
    detach::{detach, image_of},
    device::{DeviceNumber, bus, device_name, device_number, is_removable_bus, open_device, tell},
    image::MountError,
};

/// A program that was just closed may take this long to let go of its files.
const TRIES: u32 = 10;
const PAUSE: Duration = Duration::from_millis(150);

/// Why a drive did not go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EjectError {
    /// These programs use it. Empty when Windows does not say which.
    InUse(Vec<String>),
    /// It cannot be taken out.
    BuiltIn,
    AccessDenied,
    Gone,
    Other,
}

impl EjectError {
    /// A short fixed reason for logs and messages.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InUse(_) => "in_use",
            Self::BuiltIn => "built_in",
            Self::AccessDenied => "access_denied",
            Self::Gone => "drive_gone",
            Self::Other => "other",
        }
    }
}

impl From<io::Error> for EjectError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::Gone,
            io::ErrorKind::PermissionDenied => Self::AccessDenied,
            _ => Self::Other,
        }
    }
}

/// Whether the drive at `root` can be taken out. Asks no disk, so it never waits.
pub fn can_eject(root: &Path) -> bool {
    let Ok(device) = open_device(&device_name(root), 0) else { return false };
    is_disc(&device) || bus(&device).is_ok_and(is_removable_bus)
}

/// Ejects the drive at `root`, such as `E:\`. Everything written is on it when this returns.
/// Other drives on the same disk go with it. Logs `drive.eject`, so the caller must not.
pub fn eject(root: &Path) -> Result<(), EjectError> {
    let job = Job::start(events::DRIVE_EJECT);
    let result = eject_device(&device_name(root));
    match &result {
        Ok(()) => job.done(None),
        Err(error) => job.failed(error.code()),
    }
    result
}

pub(super) fn eject_device(name: &str) -> Result<(), EjectError> {
    let device = open_device(name, 0)?;
    let number = device_number(&device)?;
    if is_disc(&device) {
        return eject_media(name);
    }
    let bus = bus(&device)?;
    if !is_removable_bus(bus) {
        return Err(EjectError::BuiltIn);
    }
    // Our own handle would be in the way.
    drop(device);
    let Some(disk) = node_of(number) else { return Err(EjectError::Gone) };
    if bus == BusTypeFileBackedVirtual {
        // What is above an image is the part of Windows that shows all images.
        return eject_node(disk, name);
    }
    match parent(disk).filter(|above| is_removable(*above)) {
        Some(above) => eject_node(above, name),
        None if is_removable(disk) => eject_node(disk, name),
        // A card in a reader that stays.
        None => eject_media(name),
    }
}

fn is_disc(device: &File) -> bool {
    device_number(device).is_ok_and(|device| [FILE_DEVICE_CD_ROM.0, FILE_DEVICE_DVD.0].contains(&device.kind))
}

/// Opens the tray, lets go of a card, or unmounts a disc image.
fn eject_media(name: &str) -> Result<(), EjectError> {
    let device = open_device(name, GENERIC_READ.0)?;
    for attempt in 1.. {
        match tell(&device, FSCTL_LOCK_VOLUME) {
            Ok(()) => break,
            Err(error) if !is_busy(&error) => return Err(error.into()),
            Err(_) if attempt == TRIES => return Err(EjectError::InUse(blockers(name))),
            Err(_) => thread::sleep(PAUSE),
        }
    }
    tell(&device, FSCTL_DISMOUNT_VOLUME)?;
    if let Some(image) = image_of(&device) {
        return detach(&image).map_err(|error| match error {
            MountError::NeedsAdmin => EjectError::AccessDenied,
            MountError::NotFound => EjectError::Gone,
            _ => EjectError::Other,
        });
    }
    Ok(tell(&device, IOCTL_STORAGE_EJECT_MEDIA)?)
}

fn is_busy(error: &io::Error) -> bool {
    let code = error.raw_os_error().map(i32::cast_unsigned);
    [ERROR_ACCESS_DENIED.0, ERROR_SHARING_VIOLATION.0].map(Some).contains(&code)
}

fn eject_node(node: u32, name: &str) -> Result<(), EjectError> {
    for attempt in 1.. {
        let (mut reason, mut who) = (PNP_VETO_TYPE::default(), [0; 260]);
        // Asking for the reason also stops Windows from showing a window of its own.
        // SAFETY: both places outlive the call.
        let result = unsafe { CM_Request_Device_EjectW(node, Some(&raw mut reason), Some(&mut who), 0) };
        match result {
            CR_SUCCESS if reason == PNP_VETO_TYPE::default() => return Ok(()),
            CR_ACCESS_DENIED => return Err(EjectError::AccessDenied),
            _ if attempt == TRIES => return Err(EjectError::InUse(blockers(name))),
            _ => thread::sleep(PAUSE),
        }
    }
    Ok(())
}

fn parent(node: u32) -> Option<u32> {
    let mut above = 0;
    // SAFETY: the number outlives the call.
    (unsafe { CM_Get_Parent(&raw mut above, node, 0) } == CR_SUCCESS).then_some(above)
}

fn is_removable(node: u32) -> bool {
    let (mut can, mut size) = (0_u32, 4);
    let room = Some((&raw mut can).cast());
    // SAFETY: the number and its size outlive the call.
    let result = unsafe { CM_Get_DevNode_Registry_PropertyW(node, CM_DRP_CAPABILITIES, None, room, &raw mut size, 0) };
    result == CR_SUCCESS && can & CM_DEVCAP_REMOVABLE.0 != 0
}

/// Finds the disk with this number among all disks.
fn node_of(wanted: DeviceNumber) -> Option<u32> {
    // SAFETY: the list is ours and is freed below. Every pointer is to a value that outlives its call.
    unsafe {
        let flags = DIGCF_PRESENT | DIGCF_DEVICEINTERFACE;
        let disks = SetupDiGetClassDevsW(Some(&GUID_DEVINTERFACE_DISK), PCWSTR::null(), None, flags).ok()?;
        let mut found = None;
        for at in 0.. {
            let mut disk =
                SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInterfaces(disks, None, &GUID_DEVINTERFACE_DISK, at, &raw mut disk).is_err() {
                break;
            }
            // Room for the longest path, aligned as the structure in front of it needs.
            let mut room = [0_u64; 256];
            let detail = room.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut info = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            let size = size_of_val(&room) as u32;
            let asked =
                SetupDiGetDeviceInterfaceDetailW(disks, &raw const disk, Some(detail), size, None, Some(&raw mut info));
            if asked.is_err() {
                continue;
            }
            let path = PCWSTR((&raw const (*detail).DevicePath).cast()).to_string().unwrap_or_default();
            if open_device(&path, 0).and_then(|disk| device_number(&disk)).is_ok_and(|number| number == wanted) {
                found = Some(info.DevInst);
                break;
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(disks);
        found
    }
}

#[cfg(test)]
#[path = "../../tests/unit/drives/eject.rs"]
mod tests;
