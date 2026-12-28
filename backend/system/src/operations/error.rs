//! Why a file operation did not work, as a short fixed code.

use std::io;

use windows::{
    Win32::{Foundation as win32, UI::Shell as shell},
    core::HRESULT,
};

/// The reason one item, or a whole job, did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationError {
    AccessDenied,
    /// Another program has the file open.
    InUse,
    NotFound,
    /// Something has this name and replacing it was not allowed.
    AlreadyExists,
    /// A folder cannot go into itself, and a file cannot replace itself.
    IntoItself,
    DiskFull,
    /// The file is larger than the drive's format allows, such as 4 GB on FAT32.
    FileTooLarge,
    /// The drive or network place went away.
    DriveGone,
    ReadOnlyDrive,
    BadName,
    PathTooLong,
    /// Deleting this would be permanent, so it was not deleted.
    NoRecycleBin,
    /// Windows was asked to recycle this, but deleted it. Our own checks should prevent it.
    DeletedForGood,
    /// The cloud service could not deliver the file.
    CloudUnavailable,
    /// The virus scanner of this PC did not let it through.
    Blocked,
    /// The copy was not the same as the original, so it was removed.
    VerifyFailed,
    /// The file is marked as read-only.
    ReadOnly,
    /// It is a link, or one file with several names. The others would keep the old content.
    SeveralNames,
    /// A link to a folder cannot go to another drive. It is still where it was.
    LinkStays,
    /// This kind of file cannot hold what it was given.
    NotKept,
    /// This drive or this edition of Windows cannot do it.
    NotSupported,
    /// A server said no, or could not be asked. The code says why.
    Remote(&'static str),
    /// The job stopped before this item was finished.
    Cancelled,
    /// Windows gave a reason that has no code of ours.
    Failed,
}

impl OperationError {
    /// The fixed text for logs and for looking up what to tell the user.
    pub fn code(&self) -> &'static str {
        match self {
            Self::AccessDenied => "access_denied",
            Self::InUse => "in_use",
            Self::NotFound => "not_found",
            Self::AlreadyExists => "already_exists",
            Self::IntoItself => "into_itself",
            Self::DiskFull => "disk_full",
            Self::FileTooLarge => "file_too_large",
            Self::DriveGone => "drive_gone",
            Self::ReadOnlyDrive => "read_only_drive",
            Self::BadName => "bad_name",
            Self::PathTooLong => "path_too_long",
            Self::NoRecycleBin => "no_recycle_bin",
            Self::DeletedForGood => "deleted_for_good",
            Self::CloudUnavailable => "cloud_unavailable",
            Self::Blocked => "blocked",
            Self::VerifyFailed => "verify_failed",
            Self::ReadOnly => "read_only",
            Self::SeveralNames => "several_names",
            Self::LinkStays => "link_stays",
            Self::NotKept => "not_kept",
            Self::NotSupported => "not_supported",
            Self::Remote(code) => code,
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    /// Every other file of the job would end the same way.
    pub fn ends_all(&self) -> bool {
        matches!(self, Self::DiskFull | Self::DriveGone | Self::ReadOnlyDrive)
    }

    /// Reads a failure from the copy engine or from Windows itself.
    pub(super) fn from_windows(result: HRESULT) -> Self {
        match result {
            shell::COPYENGINE_E_ACCESSDENIED_READONLY
            | shell::COPYENGINE_E_ACCESS_DENIED_DEST
            | shell::COPYENGINE_E_ACCESS_DENIED_SRC
            | shell::COPYENGINE_E_REQUIRES_ELEVATION => Self::AccessDenied,
            shell::COPYENGINE_E_SHARING_VIOLATION_DEST | shell::COPYENGINE_E_SHARING_VIOLATION_SRC => Self::InUse,
            shell::COPYENGINE_E_PATH_NOT_FOUND_DEST | shell::COPYENGINE_E_PATH_NOT_FOUND_SRC => Self::NotFound,
            shell::COPYENGINE_E_ALREADY_EXISTS_FOLDER
            | shell::COPYENGINE_E_ALREADY_EXISTS_NORMAL
            | shell::COPYENGINE_E_ALREADY_EXISTS_READONLY
            | shell::COPYENGINE_E_ALREADY_EXISTS_SYSTEM
            | shell::COPYENGINE_E_FILE_IS_FLD_DEST
            | shell::COPYENGINE_E_FLD_IS_FILE_DEST => Self::AlreadyExists,
            shell::COPYENGINE_E_SAME_FILE | shell::COPYENGINE_E_DEST_SUBTREE | shell::COPYENGINE_E_DEST_SAME_TREE => {
                Self::IntoItself
            }
            shell::COPYENGINE_E_DISK_FULL
            | shell::COPYENGINE_E_DISK_FULL_CLEAN
            | shell::COPYENGINE_E_REMOVABLE_FULL => Self::DiskFull,
            shell::COPYENGINE_E_FILE_TOO_LARGE => Self::FileTooLarge,
            // Windows gives CANT_REACH_SOURCE and RECYCLE_UNKNOWN_ERROR the same number.
            shell::COPYENGINE_E_CANT_REACH_SOURCE
            | shell::COPYENGINE_E_NET_DISCONNECT_DEST
            | shell::COPYENGINE_E_NET_DISCONNECT_SRC => Self::DriveGone,
            shell::COPYENGINE_E_INVALID_FILES_DEST | shell::COPYENGINE_E_INVALID_FILES_SRC => Self::BadName,
            shell::COPYENGINE_E_PATH_TOO_DEEP_DEST
            | shell::COPYENGINE_E_PATH_TOO_DEEP_SRC
            | shell::COPYENGINE_E_NEWFILE_NAME_TOO_LONG
            | shell::COPYENGINE_E_NEWFOLDER_NAME_TOO_LONG => Self::PathTooLong,
            shell::COPYENGINE_E_RECYCLE_BIN_NOT_FOUND
            | shell::COPYENGINE_E_RECYCLE_FORCE_NUKE
            | shell::COPYENGINE_E_RECYCLE_PATH_TOO_LONG
            | shell::COPYENGINE_E_RECYCLE_SIZE_TOO_BIG => Self::NoRecycleBin,
            shell::COPYENGINE_E_INTERNET_ITEM_STORAGE_PROVIDER_ERROR
            | shell::COPYENGINE_E_INTERNET_ITEM_STORAGE_PROVIDER_PAUSED
            | shell::COPYENGINE_E_INTERNET_ITEM_UNAVAILABLE => Self::CloudUnavailable,
            shell::COPYENGINE_E_CANCELLED | shell::COPYENGINE_E_USER_CANCELLED | win32::E_ABORT => Self::Cancelled,
            other => Self::from_win32(other),
        }
    }

    fn from_win32(result: HRESULT) -> Self {
        let reasons = [
            (win32::ERROR_ACCESS_DENIED, Self::AccessDenied),
            (win32::ERROR_ELEVATION_REQUIRED, Self::AccessDenied),
            (win32::ERROR_SHARING_VIOLATION, Self::InUse),
            (win32::ERROR_LOCK_VIOLATION, Self::InUse),
            (win32::ERROR_FILE_NOT_FOUND, Self::NotFound),
            (win32::ERROR_PATH_NOT_FOUND, Self::NotFound),
            (win32::ERROR_FILE_EXISTS, Self::AlreadyExists),
            (win32::ERROR_ALREADY_EXISTS, Self::AlreadyExists),
            (win32::ERROR_DISK_FULL, Self::DiskFull),
            (win32::ERROR_HANDLE_DISK_FULL, Self::DiskFull),
            (win32::ERROR_FILE_TOO_LARGE, Self::FileTooLarge),
            (win32::ERROR_INVALID_DRIVE, Self::DriveGone),
            (win32::ERROR_NOT_READY, Self::DriveGone),
            (win32::ERROR_DEV_NOT_EXIST, Self::DriveGone),
            (win32::ERROR_DEVICE_NOT_CONNECTED, Self::DriveGone),
            (win32::ERROR_BAD_NETPATH, Self::DriveGone),
            (win32::ERROR_NETNAME_DELETED, Self::DriveGone),
            (win32::ERROR_BAD_NET_NAME, Self::DriveGone),
            (win32::ERROR_NETWORK_UNREACHABLE, Self::DriveGone),
            (win32::ERROR_UNEXP_NET_ERR, Self::DriveGone),
            (win32::ERROR_SEM_TIMEOUT, Self::DriveGone),
            (win32::ERROR_CONNECTION_ABORTED, Self::DriveGone),
            (win32::ERROR_NO_SUCH_DEVICE, Self::DriveGone),
            (win32::ERROR_FILE_INVALID, Self::DriveGone),
            (win32::ERROR_WRITE_PROTECT, Self::ReadOnlyDrive),
            (win32::ERROR_INVALID_NAME, Self::BadName),
            (win32::ERROR_FILENAME_EXCED_RANGE, Self::PathTooLong),
            (win32::ERROR_VIRUS_INFECTED, Self::Blocked),
            (win32::ERROR_VIRUS_DELETED, Self::Blocked),
            (win32::ERROR_CANCELLED, Self::Cancelled),
            (win32::ERROR_REQUEST_ABORTED, Self::Cancelled),
        ];
        reasons.iter().find(|(code, _)| code.to_hresult() == result).map_or(Self::Failed, |(_, reason)| *reason)
    }
}

impl From<windows::core::Error> for OperationError {
    fn from(error: windows::core::Error) -> Self {
        Self::from_windows(error.code())
    }
}

impl From<io::Error> for OperationError {
    fn from(error: io::Error) -> Self {
        Self::from(windows::core::Error::from(error))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/error.rs"]
mod tests;
