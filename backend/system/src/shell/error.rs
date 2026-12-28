//! Why something could not be opened, as a short fixed code.

use std::io;

use windows::{
    Win32::Foundation as win32,
    core::{Error, HRESULT},
};

/// The reason a file, app or place did not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellError {
    NotFound,
    AccessDenied,
    /// The user closed Windows' chooser, or said no to its warning.
    Cancelled,
    /// No app is set for this kind of file, or the chosen app is gone.
    NoApp,
    /// The program only runs as administrator.
    NeedsAdmin,
    /// A batch file could read this name as a command.
    UnsafeName,
    /// Windows gave a reason that has no code of ours.
    Failed,
}

impl ShellError {
    /// The fixed text for logs and for looking up what to tell the user.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::AccessDenied => "access_denied",
            Self::Cancelled => "cancelled",
            Self::NoApp => "no_app",
            Self::NeedsAdmin => "needs_admin",
            Self::UnsafeName => "unsafe_name",
            Self::Failed => "failed",
        }
    }
}

impl From<Error> for ShellError {
    fn from(error: Error) -> Self {
        let reasons = [
            (win32::ERROR_FILE_NOT_FOUND, Self::NotFound),
            (win32::ERROR_PATH_NOT_FOUND, Self::NotFound),
            (win32::ERROR_ACCESS_DENIED, Self::AccessDenied),
            (win32::ERROR_CANCELLED, Self::Cancelled),
            (win32::ERROR_NO_ASSOCIATION, Self::NoApp),
        ];
        let is = |result: HRESULT| result == error.code();
        reasons.iter().find(|(code, _)| is(code.to_hresult())).map_or(Self::Failed, |(_, reason)| *reason)
    }
}

impl From<io::Error> for ShellError {
    fn from(error: io::Error) -> Self {
        Self::from(Error::from(error))
    }
}
