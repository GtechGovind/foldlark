//! Drives that BitLocker protects. Windows asks for the password in its own window, so it never comes near this app.

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, PROPERTYKEY},
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::{
            Shell::{
                IShellItem2, PropertiesSystem::PSGetPropertyKeyFromName, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
                SHCreateItemFromParsingName, SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_HIDE,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use super::{tools::letter, watch::look_again};
use crate::{operations::com::on_com_thread, shell::ShellError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    /// Nobody protected it, or this Windows cannot.
    Off,
    On,
    /// Nothing on it can be read before it is unlocked.
    Locked,
    /// It is being protected or freed just now, or protection is paused.
    Changing,
}

/// What BitLocker says about the drive at `root`. `None` when it says nothing. Asks for no rights.
pub fn protection(root: &Path) -> Option<Protection> {
    let root = HSTRING::from(root);
    let ask = || {
        let mut key = PROPERTYKEY::default();
        // SAFETY: this thread has COM. The texts and the key live until the calls return.
        unsafe {
            PSGetPropertyKeyFromName(w!("System.Volume.BitLockerProtection"), &mut key).ok()?;
            let drive: IShellItem2 = SHCreateItemFromParsingName(&root, None).ok()?;
            drive.GetInt32(&key).ok()
        }
    };
    meaning(on_com_thread(ask).ok()??)
}

/// The numbers are the same in every Windows since the seventh.
fn meaning(number: i32) -> Option<Protection> {
    Some(match number {
        1 => Protection::On,
        2 => Protection::Off,
        3..=5 | 8 => Protection::Changing,
        6 => Protection::Locked,
        _ => return None,
    })
}

/// Opens the window of Windows that asks for the password or the key, and waits until it is closed.
/// `Cancelled` when the drive is still locked then.
pub fn unlock(root: &Path) -> Result<(), ShellError> {
    let letter = letter(root).ok_or(ShellError::NotFound)?;
    Command::new(program("bdeunlock.exe")).arg(format!("{}:", char::from(letter))).status()?;
    if protection(root) == Some(Protection::Locked) {
        return Err(ShellError::Cancelled);
    }
    look_again();
    Ok(())
}

/// Locks the drive. Windows first asks for an administrator, because it wants one for that.
/// `Failed` when a program still uses the drive.
pub fn lock(root: &Path) -> Result<(), ShellError> {
    let letter = letter(root).filter(|_| !is_own(root)).ok_or(ShellError::AccessDenied)?;
    let ended = on_com_thread(|| run_as_admin(&program("manage-bde.exe"), &format!("-lock {}:", char::from(letter))))??;
    if ended != 0 {
        return Err(ShellError::Failed);
    }
    look_again();
    Ok(())
}

/// Whether Windows runs from this drive. That one is never locked while it does.
pub(super) fn is_own(root: &Path) -> bool {
    env::var_os("SystemDrive").is_some_and(|own| letter(Path::new(&own)) == letter(root))
}

fn program(name: &str) -> PathBuf {
    super::tools::program(name)
}

/// Waits for the program and gives the number it ended with.
fn run_as_admin(program: &Path, arguments: &str) -> Result<u32, ShellError> {
    let (program, arguments) = (HSTRING::from(program), HSTRING::from(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    let mut ended = 0;
    // SAFETY: `info` has its size set, and the texts it points to live through the call. The process is open until it
    // is closed here, once.
    unsafe {
        ShellExecuteExW(&mut info)?;
        WaitForSingleObject(info.hProcess, INFINITE);
        let result = GetExitCodeProcess(info.hProcess, &mut ended);
        // Nothing can be done when closing fails.
        let _ = CloseHandle(info.hProcess);
        result?;
    }
    Ok(ended)
}

#[cfg(test)]
#[path = "../../tests/unit/drives/bitlocker.rs"]
mod tests;
