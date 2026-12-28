//! Why a folder or drive could not be read.

use std::io;
use windows::Win32::Foundation as win;

/// The few reasons the user can do something about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderError {
    AccessDenied,
    NotFound,
    /// The path leads to a file.
    NotAFolder,
    /// The path is relative, or contains something no path may contain.
    BadPath,
    /// The drive was removed, or has no disc or card in it.
    DriveGone,
    Network,
    Other,
}

impl FolderError {
    /// The short fixed reason used in logs and to choose the message.
    pub fn code(&self) -> &'static str {
        match self {
            Self::AccessDenied => "access_denied",
            Self::NotFound => "not_found",
            Self::NotAFolder => "not_a_folder",
            Self::BadPath => "bad_path",
            Self::DriveGone => "drive_gone",
            Self::Network => "network",
            Self::Other => "other",
        }
    }

    fn from_windows(code: win::WIN32_ERROR) -> Self {
        match code {
            win::ERROR_ACCESS_DENIED | win::ERROR_LOGON_FAILURE => Self::AccessDenied,
            win::ERROR_FILE_NOT_FOUND | win::ERROR_PATH_NOT_FOUND | win::ERROR_DELETE_PENDING => Self::NotFound,
            win::ERROR_DIRECTORY => Self::NotAFolder,
            win::ERROR_INVALID_NAME | win::ERROR_BAD_PATHNAME | win::ERROR_FILENAME_EXCED_RANGE => Self::BadPath,
            win::ERROR_NOT_READY
            | win::ERROR_INVALID_DRIVE
            | win::ERROR_NO_SUCH_DEVICE
            | win::ERROR_NO_MEDIA_IN_DRIVE
            | win::ERROR_DEVICE_NOT_CONNECTED
            | win::ERROR_DEVICE_REMOVED
            | win::ERROR_UNRECOGNIZED_VOLUME
            | win::ERROR_FILE_INVALID => Self::DriveGone,
            win::ERROR_REM_NOT_LIST
            | win::ERROR_BAD_NETPATH
            | win::ERROR_DEV_NOT_EXIST
            | win::ERROR_UNEXP_NET_ERR
            | win::ERROR_NETNAME_DELETED
            | win::ERROR_BAD_NET_NAME
            | win::ERROR_SEM_TIMEOUT
            | win::ERROR_NO_NET_OR_BAD_PATH
            | win::ERROR_NO_NETWORK
            | win::ERROR_CONNECTION_UNAVAIL
            | win::ERROR_NETWORK_UNREACHABLE
            | win::ERROR_HOST_UNREACHABLE => Self::Network,
            _ => Self::Other,
        }
    }
}

impl From<windows::core::Error> for FolderError {
    fn from(error: windows::core::Error) -> Self {
        win::WIN32_ERROR::from_error(&error).map_or(Self::Other, Self::from_windows)
    }
}

/// The reason of the call that failed on this thread just now. A folder that is being deleted answers "access
/// denied" until the last program lets go of it, and only the reason behind that says that it is gone.
pub(super) fn just_now(error: FolderError) -> FolderError {
    windows_core::link!("ntdll.dll" "system" fn RtlGetLastNtStatus() -> win::NTSTATUS);
    // SAFETY: a plain question about this thread.
    match (error, unsafe { RtlGetLastNtStatus() }) {
        (FolderError::AccessDenied, win::STATUS_DELETE_PENDING | win::STATUS_FILE_DELETED) => FolderError::NotFound,
        _ => error,
    }
}

impl From<io::Error> for FolderError {
    fn from(error: io::Error) -> Self {
        match error.raw_os_error() {
            Some(code) => Self::from_windows(win::WIN32_ERROR(code.cast_unsigned())),
            None => Self::Other,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/folders/error.rs"]
mod tests;
