//! Starts a program with admin rights. Windows asks the user first.

use std::{
    ffi::OsStr,
    fs::OpenOptions,
    os::windows::{
        fs::OpenOptionsExt,
        io::{FromRawHandle, OwnedHandle},
    },
    path::Path,
};

use windows::{
    Win32::{
        Storage::FileSystem::FILE_SHARE_READ,
        UI::{
            Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::{SHOW_WINDOW_CMD, SW_HIDE},
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use super::{ShellError, pipe::Started};
use crate::operations::on_com_thread;

/// Starts `program` with admin rights and without a window of its own. `Cancelled` when the user said no to Windows.
///
/// Until Windows has started it, nobody can write to the file or put another one in its place.
pub fn start_as_admin(program: &Path, arguments: &OsStr) -> Result<Started, ShellError> {
    let _unchanged = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(program)?;
    on_com_thread(|| run_as_admin(program, arguments, SW_HIDE))??.ok_or(ShellError::Failed)
}

/// `None` when Windows does not say which process it is. Only on a COM thread.
pub(super) fn run_as_admin(
    program: &Path,
    arguments: &OsStr,
    window: SHOW_WINDOW_CMD,
) -> Result<Option<Started>, ShellError> {
    let (program, arguments) = (HSTRING::from(program), HSTRING::from(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // This thread ends right after the call, so Windows must finish its work before returning.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: window.0,
        ..Default::default()
    };
    // SAFETY: `info` has its size set, and the texts it points to live through the call.
    unsafe { ShellExecuteExW(&mut info) }?;
    // SAFETY: Windows gave us this handle, and nobody else owns it.
    let process = |process| unsafe { OwnedHandle::from_raw_handle(process) };
    Ok((!info.hProcess.is_invalid()).then(|| process(info.hProcess.0).into()))
}
