//! The tools of Windows for a drive: format, check, optimise and clean up. We only open them.

use std::{
    env,
    path::{Path, PathBuf},
};

use backend_core::logs::{Job, events};
use windows::{
    Win32::UI::{
        Shell::{
            SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHFMT_ID_DEFAULT, SHFMT_OPT_NONE, SHFormatDrive, ShellExecuteExW,
        },
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
    core::{HSTRING, PCWSTR, w},
};

use super::bitlocker::is_own;
use crate::{
    operations::com::on_com_thread,
    shell::{ShellError, Verb, run_verb},
    window::front_window,
};

/// What the window for formatting answers when nothing was formatted.
const CLOSED: u32 = 0xFFFF_FFFE;
const NOT_POSSIBLE: u32 = 0xFFFF_FFFD;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveTool {
    Format,
    /// Windows has the check on the page "Tools" of the drive's properties.
    Check,
    Optimise,
    Clean,
    /// Turning protection on and off, and its keys.
    BitLocker,
}

/// Whether formatting makes sense: not for the drive Windows runs from.
pub fn can_format(root: &Path) -> bool {
    letter(root).is_some() && !is_own(root)
}

/// The letter of `C:\` or `C:`. `None` for a folder such as `C:\Data`, also when that is a drive of its own: what is done
/// with a letter must never reach the drive around it.
pub(super) fn letter(root: &Path) -> Option<u8> {
    match root.as_os_str().as_encoded_bytes() {
        [letter, b':'] | [letter, b':', b'\\'] if letter.is_ascii_alphabetic() => Some(letter.to_ascii_uppercase()),
        _ => None,
    }
}

/// Opens the tool for the drive at `root`. Formatting returns when its window is closed. Nothing is changed before the
/// user says so in the window of Windows.
pub fn open_tool(root: &Path, tool: DriveTool) -> Result<(), ShellError> {
    let letter = letter(root).ok_or(ShellError::NotFound)?;
    if tool == DriveTool::Check {
        return run_verb(root, Verb::Properties);
    }
    let job = Job::start(events::FILE_OPEN);
    let result = match tool {
        DriveTool::Format if !can_format(root) => Err(ShellError::AccessDenied),
        DriveTool::Format => on_com_thread(|| format(letter)).map_err(ShellError::from).flatten(),
        DriveTool::Clean => start(program("cleanmgr.exe"), &format!("/d {}:", char::from(letter))),
        DriveTool::BitLocker => start(program("control.exe"), "/name Microsoft.BitLockerDriveEncryption"),
        _ => start(program("dfrgui.exe"), ""),
    };
    match result {
        Ok(()) => job.done(None),
        // Dropping the job logs that it was cancelled.
        Err(ShellError::Cancelled) => return Ok(()),
        Err(error) => job.failed(error.code()),
    }
    result
}

fn format(letter: u8) -> Result<(), ShellError> {
    let window = front_window().unwrap_or_default();
    // SAFETY: the window is ours or none, and the call only returns when the user has closed the window it opens.
    match unsafe { SHFormatDrive(window, u32::from(letter - b'A'), SHFMT_ID_DEFAULT, SHFMT_OPT_NONE) } {
        CLOSED => Err(ShellError::Cancelled),
        NOT_POSSIBLE => Err(ShellError::Failed),
        // Anything else was said to the user by that window.
        _ => Ok(()),
    }
}

pub(super) fn program(name: &str) -> PathBuf {
    let windows = env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    windows.join("System32").join(name)
}

/// Windows asks the user first where the tool needs an administrator.
fn start(program: PathBuf, arguments: &str) -> Result<(), ShellError> {
    let (program, arguments) = (HSTRING::from(program.as_path()), HSTRING::from(arguments));
    let open = || {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // This thread ends right after the call, so Windows must finish its work before returning.
            fMask: SEE_MASK_NOASYNC,
            lpVerb: w!("open"),
            lpFile: PCWSTR(program.as_ptr()),
            lpParameters: PCWSTR(arguments.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: `info` has its size set, and the texts it points to live through the call.
        Ok(unsafe { ShellExecuteExW(&mut info) }?)
    };
    on_com_thread(open)?
}

#[cfg(test)]
#[path = "../../tests/unit/drives/tools.rs"]
mod tests;
