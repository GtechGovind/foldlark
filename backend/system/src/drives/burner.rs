//! Windows' own way to write files on a disc: they wait in a folder, and a window of Windows writes them.

use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Storage::Imapi::{
            IDiscFormat2Data, IDiscMaster2, IDiscRecorder2, MsftDiscFormat2Data, MsftDiscMaster2, MsftDiscRecorder2,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
            IO::DeviceIoControl,
            Ioctl::IOCTL_STORAGE_CHECK_VERIFY2,
        },
        UI::Shell::{CDBurn, FOLDERID_CDBurning, ICDBurn, KF_FLAG_CREATE, SHGetKnownFolderPath},
    },
    core::Result,
};

use super::{
    DriveKind, bit,
    device::{device_name, device_number, open_device},
    kind, letters, text,
};
use crate::{operations::on_com_thread, shell::ShellError, window::front_window};

/// Whether a disc that takes files is in the burner that Windows uses. Without a disc drive this is answered at once.
pub fn can_burn() -> bool {
    let discs = (b'A'..=b'Z').filter(|letter| letters() & bit(*letter) != 0);
    let mut discs = discs.map(|letter| PathBuf::from(format!(r"{}:\", char::from(letter))));
    // Asking the burner itself takes a moment, and most PCs have none.
    discs.any(|root| kind(&root) == DriveKind::Disc && has_disc(&root))
        && on_com_thread(|| takes_files().unwrap_or(false)).unwrap_or(false)
}

/// The folder where files wait for the disc.
pub fn burn_folder() -> std::result::Result<PathBuf, ShellError> {
    // SAFETY: Windows gives a text that ends with a zero, and it is freed after its last use.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_CDBurning, KF_FLAG_CREATE, None)?;
        let folder = OsString::from_wide(path.as_wide()).into();
        CoTaskMemFree(Some(path.as_ptr().cast()));
        Ok(folder)
    }
}

/// Opens the window of Windows that writes everything in [`burn_folder`] on the disc, after the user says so there.
/// Returns when that window is closed.
pub fn open_burner() -> std::result::Result<(), ShellError> {
    let open = || {
        let window = front_window().unwrap_or_default();
        // SAFETY: this thread has COM, and the window is ours or none.
        unsafe { burner()?.Burn(window) }
    };
    Ok(on_com_thread(open)??)
}

fn burner() -> Result<ICDBurn> {
    // SAFETY: only called on threads with COM.
    unsafe { CoCreateInstance(&CDBurn, None, CLSCTX_INPROC_SERVER) }
}

/// Does not turn the disc.
fn has_disc(root: &Path) -> bool {
    use std::os::windows::io::AsRawHandle;
    let Ok(drive) = open_device(&device_name(root), 0) else { return false };
    let drive = windows::Win32::Foundation::HANDLE(drive.as_raw_handle());
    // SAFETY: the handle is open and no memory is passed.
    unsafe { DeviceIoControl(drive, IOCTL_STORAGE_CHECK_VERIFY2, None, 0, None, 0, None, None) }.is_ok()
}

fn takes_files() -> Result<bool> {
    let mut letter = [0; 8];
    // SAFETY: this thread has COM, and all values outlive their calls.
    unsafe {
        let burner = burner()?;
        if !burner.HasRecordableDrive()?.as_bool() {
            return Ok(false);
        }
        burner.GetRecorderDriveLetter(&mut letter)?;
        let number = |name: &str| open_device(name, 0).and_then(|device| device_number(&device)).ok();
        let Some(wanted) = number(&device_name(Path::new(&text(&letter)))) else { return Ok(false) };
        let all: IDiscMaster2 = CoCreateInstance(&MsftDiscMaster2, None, CLSCTX_INPROC_SERVER)?;
        for at in 0..all.Count()? {
            // It is the name of the device too.
            let id = all.get_Item(at)?;
            if number(&id.to_string()) != Some(wanted) {
                continue;
            }
            let recorder: IDiscRecorder2 = CoCreateInstance(&MsftDiscRecorder2, None, CLSCTX_INPROC_SERVER)?;
            recorder.InitializeDiscRecorder(&id)?;
            let format: IDiscFormat2Data = CoCreateInstance(&MsftDiscFormat2Data, None, CLSCTX_INPROC_SERVER)?;
            return Ok(format.IsCurrentMediaSupported(&recorder)?.as_bool());
        }
    }
    Ok(false)
}

#[cfg(test)]
#[path = "../../tests/unit/drives/burner.rs"]
mod tests;
