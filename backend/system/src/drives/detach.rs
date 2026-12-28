//! Takes a mounted disc image away again. Ejecting only its disc would leave an empty drive behind.

use std::{
    ffi::OsString,
    fs::File,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    ptr::null_mut,
};

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, HANDLE},
        Storage::Vhd::{
            DETACH_VIRTUAL_DISK_FLAG_NONE, DetachVirtualDisk, GET_STORAGE_DEPENDENCY_FLAG_DISK_HANDLE,
            GET_STORAGE_DEPENDENCY_FLAG_HOST_VOLUMES, GetStorageDependencyInformation, OPEN_VIRTUAL_DISK_FLAG_NONE,
            OpenVirtualDisk, STORAGE_DEPENDENCY_INFO, STORAGE_DEPENDENCY_INFO_VERSION_2, VIRTUAL_DISK_ACCESS_DETACH,
            VIRTUAL_STORAGE_TYPE, VIRTUAL_STORAGE_TYPE_DEVICE_ISO, VIRTUAL_STORAGE_TYPE_VENDOR_MICROSOFT,
        },
    },
    core::HSTRING,
};

use super::image::{MountError, succeeded};

/// The image file behind this drive. None for a real disc.
pub(super) fn image_of(device: &File) -> Option<PathBuf> {
    // Room for the texts behind the entry, aligned as the structure needs.
    let mut room = vec![0_u64; 8 * 1024];
    let info = room.as_mut_ptr().cast::<STORAGE_DEPENDENCY_INFO>();
    let size = (room.len() * size_of::<u64>()) as u32;
    let flags = GET_STORAGE_DEPENDENCY_FLAG_HOST_VOLUMES | GET_STORAGE_DEPENDENCY_FLAG_DISK_HANDLE;
    // SAFETY: the room is as long as said and lives to the end. Windows fills one entry when it counts one, and its
    // texts are in the same room.
    unsafe {
        (*info).Version = STORAGE_DEPENDENCY_INFO_VERSION_2;
        let handle = HANDLE(device.as_raw_handle());
        if GetStorageDependencyInformation(handle, flags, size, info, None) != ERROR_SUCCESS
            || (*info).NumberEntries == 0
        {
            return None;
        }
        let entry = &(*info).Anonymous.Version2Entries[0];
        if entry.HostVolumeName.is_null() || entry.DependentVolumeRelativePath.is_null() {
            return None;
        }
        let mut path: OsString = entry.HostVolumeName.to_hstring().to_os_string();
        path.push(entry.DependentVolumeRelativePath.to_hstring().to_os_string());
        Some(path.into())
    }
}

pub(super) fn detach(image: &Path) -> Result<(), MountError> {
    let kind = VIRTUAL_STORAGE_TYPE {
        DeviceId: VIRTUAL_STORAGE_TYPE_DEVICE_ISO,
        VendorId: VIRTUAL_STORAGE_TYPE_VENDOR_MICROSOFT,
    };
    let (path, mut disk) = (HSTRING::from(image), HANDLE(null_mut()));
    let (access, flags) = (VIRTUAL_DISK_ACCESS_DETACH, OPEN_VIRTUAL_DISK_FLAG_NONE);
    // SAFETY: all values outlive the call.
    succeeded(unsafe { OpenVirtualDisk(&raw const kind, &path, access, flags, None, &raw mut disk) })?;
    // SAFETY: the handle was just opened and has no other owner.
    let disk = unsafe { OwnedHandle::from_raw_handle(disk.0) };
    // SAFETY: the handle is open.
    succeeded(unsafe { DetachVirtualDisk(HANDLE(disk.as_raw_handle()), DETACH_VIRTUAL_DISK_FLAG_NONE, 0) })
}
