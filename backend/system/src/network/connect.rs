//! Signing in to other PCs, and network folders with a drive letter. All questions are asked by windows of Windows.

use std::path::{Component, Path, Prefix};

use backend_core::navigation::server_name;
use windows::{
    Win32::{
        Foundation::{
            ERROR_CANCELLED, ERROR_DEVICE_IN_USE, ERROR_NOT_CONNECTED, ERROR_OPEN_FILES,
            ERROR_SESSION_CREDENTIAL_CONFLICT, HWND, NO_ERROR, WIN32_ERROR,
        },
        NetworkManagement::WNet::{
            CONNDLG_RO_PATH, CONNECT_INTERACTIVE, CONNECT_PROMPT, CONNECT_UPDATE_PROFILE, CONNECTDLGSTRUCT_FLAGS,
            CONNECTDLGSTRUCTW, NET_CONNECT_FLAGS, NETRESOURCEW, RESOURCETYPE_ANY, RESOURCETYPE_DISK,
            WNetAddConnection3W, WNetCancelConnection2W, WNetConnectionDialog1W, WNetGetConnectionW,
        },
        System::Threading::GetCurrentProcessId,
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use crate::folders::FolderError;

/// What the dialog of Windows answers when the user closed it.
const CLOSED: u32 = u32::MAX;

/// Why a network place was not connected or let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectError {
    /// The user closed the window of Windows. That is no failure.
    Cancelled,
    /// Files on it are open in a program.
    InUse,
    /// The user is signed in to that PC with another name, and Windows allows only one.
    OtherName,
    Folder(FolderError),
}

impl ConnectError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::InUse => "in_use",
            Self::OtherName => "other_name",
            Self::Folder(error) => error.code(),
        }
    }
}

fn result(code: WIN32_ERROR) -> Result<(), ConnectError> {
    match code {
        NO_ERROR => Ok(()),
        ERROR_CANCELLED | WIN32_ERROR(CLOSED) => Err(ConnectError::Cancelled),
        ERROR_OPEN_FILES | ERROR_DEVICE_IN_USE => Err(ConnectError::InUse),
        ERROR_SESSION_CREDENTIAL_CONFLICT => Err(ConnectError::OtherName),
        code => Err(ConnectError::Folder(code.into())),
    }
}

/// Asks for a name and password in the window of Windows, and signs in to the PC that `path` is on.
///
/// We never see what the user types. Windows remembers it when the user ticks that.
pub fn sign_in(path: &Path) -> Result<(), ConnectError> {
    // Signing in to a PC is signing in to this share, which every one has.
    let place = match server_name(path) {
        Some(server) => format!(r"\\{server}\IPC$"),
        None => share_of(path).ok_or(ConnectError::Folder(FolderError::BadPath))?,
    };
    let mut place = wide(&place);
    let resource =
        NETRESOURCEW { dwType: RESOURCETYPE_ANY, lpRemoteName: PWSTR(place.as_mut_ptr()), ..Default::default() };
    let flags = NET_CONNECT_FLAGS(CONNECT_INTERACTIVE.0 | CONNECT_PROMPT.0);
    // SAFETY: the resource and its name live until the call returns.
    result(unsafe { WNetAddConnection3W(owner(), &resource, PCWSTR::null(), PCWSTR::null(), flags) })
}

/// Opens the window of Windows that gives a network folder a drive letter. `folder` is filled in when it is known.
pub fn map_drive(folder: Option<&Path>) -> Result<(), ConnectError> {
    let mut place = folder.map(|folder| wide(&folder.to_string_lossy()));
    let mut resource = NETRESOURCEW { dwType: RESOURCETYPE_DISK, ..Default::default() };
    if let Some(place) = &mut place {
        resource.lpRemoteName = PWSTR(place.as_mut_ptr());
    }
    let mut dialog = CONNECTDLGSTRUCTW {
        cbStructure: size_of::<CONNECTDLGSTRUCTW>() as u32,
        hwndOwner: owner().unwrap_or_default(),
        lpConnRes: &mut resource,
        // Windows shows a name that is filled in only when it cannot be changed.
        dwFlags: if place.is_some() { CONNDLG_RO_PATH } else { CONNECTDLGSTRUCT_FLAGS(0) },
        dwDevNum: 0,
    };
    // SAFETY: all of it lives until the window is closed, which is when the call returns.
    result(unsafe { WNetConnectionDialog1W(&mut dialog) })
}

/// Takes the letter of a network drive away, also for the next start of Windows. With `force`, files that are open
/// in programs lose what was not saved.
pub fn disconnect(root: &Path, force: bool) -> Result<(), ConnectError> {
    let name = root.to_string_lossy();
    let name = HSTRING::from(name.trim_end_matches('\\'));
    // SAFETY: the text lives until the call returns.
    match unsafe { WNetCancelConnection2W(&name, CONNECT_UPDATE_PROFILE, force) } {
        // Someone else was faster, and the drive is as gone as the user wants it.
        ERROR_NOT_CONNECTED => Ok(()),
        code => result(code),
    }
}

/// `\\server\share`, or the drive letter that stands for it.
fn share_of(path: &Path) -> Option<String> {
    let Some(Component::Prefix(prefix)) = path.components().next() else { return None };
    match prefix.kind() {
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            Some(format!(r"\\{}\{}", server.to_string_lossy(), share.to_string_lossy()))
        }
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => remote_name(letter),
        _ => None,
    }
}

/// The network folder that a drive letter stands for, also while its PC does not answer.
fn remote_name(letter: u8) -> Option<String> {
    let (letter, mut name) = (HSTRING::from(format!("{}:", char::from(letter))), vec![0; 1024]);
    let mut length = name.len() as u32;
    // SAFETY: the buffer is as long as `length` says, and all of it lives until the call returns.
    // It says that there is no connection while the PC is silent, but gives the name all the same.
    let _ = unsafe { WNetGetConnectionW(&letter, Some(PWSTR(name.as_mut_ptr())), &mut length) };
    let end = name.iter().position(|unit| *unit == 0)?;
    (end > 0).then(|| String::from_utf16_lossy(&name[..end]))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Our window, when it is the one in front, so that the window of Windows comes up over it.
fn owner() -> Option<HWND> {
    let mut process = 0;
    // SAFETY: only reads which window is in front, and whose it is.
    unsafe {
        let window = GetForegroundWindow();
        GetWindowThreadProcessId(window, Some(&mut process));
        (process == GetCurrentProcessId()).then_some(window)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/network/connect.rs"]
mod tests;
