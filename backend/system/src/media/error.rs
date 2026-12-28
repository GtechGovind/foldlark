use std::io;
use windows::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};

/// Why a picture, icon or file could not be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaError {
    NotFound,
    AccessDenied,
    /// Another program does not let anyone read it.
    InUse,
    /// Reading it would start a download.
    CloudOnly,
    /// Windows cannot open this kind of picture.
    NoCodec,
    Damaged,
    TooLarge,
    /// An animation or pages, where one picture was wanted.
    ManyPictures,
    ReadFailed,
    /// Windows itself failed, not the file.
    Windows,
    /// The caller asked to stop.
    Stopped,
}

impl MediaError {
    /// A short fixed reason for logs and messages.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::AccessDenied => "access_denied",
            Self::InUse => "in_use",
            Self::CloudOnly => "cloud_only",
            Self::NoCodec => "no_codec",
            Self::Damaged => "damaged",
            Self::TooLarge => "too_large",
            Self::ManyPictures => "many_pictures",
            Self::ReadFailed => "read_failed",
            Self::Windows => "windows_error",
            Self::Stopped => "stopped",
        }
    }
}

impl From<windows::core::Error> for MediaError {
    fn from(_: windows::core::Error) -> Self {
        Self::Windows
    }
}

impl From<io::Error> for MediaError {
    fn from(error: io::Error) -> Self {
        let number = error.raw_os_error().unwrap_or_default() as u32;
        match error.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::AccessDenied,
            _ if [ERROR_SHARING_VIOLATION.0, ERROR_LOCK_VIOLATION.0].contains(&number) => Self::InUse,
            _ => Self::ReadFailed,
        }
    }
}
