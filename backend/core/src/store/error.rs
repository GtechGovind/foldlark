use rusqlite::ErrorCode;
use std::io::{self, ErrorKind};

/// Why the database could not be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    AccessDenied,
    DiskFull,
    Damaged,
    /// Another program holds the file.
    InUse,
    /// A newer version of the app wrote it. It is left alone.
    TooNew,
    Failed,
}

impl StoreError {
    /// A short fixed reason, for logs and for the frontend to turn into words.
    pub fn code(&self) -> &'static str {
        match self {
            Self::AccessDenied => "access_denied",
            Self::DiskFull => "disk_full",
            Self::Damaged => "damaged",
            Self::InUse => "in_use",
            Self::TooNew => "too_new",
            Self::Failed => "failed",
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => Self::Damaged,
            Some(ErrorCode::DiskFull) => Self::DiskFull,
            Some(ErrorCode::PermissionDenied | ErrorCode::ReadOnly | ErrorCode::CannotOpen) => Self::AccessDenied,
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::InUse,
            _ => Self::Failed,
        }
    }
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::PermissionDenied => Self::AccessDenied,
            ErrorKind::StorageFull => Self::DiskFull,
            _ => Self::Failed,
        }
    }
}
