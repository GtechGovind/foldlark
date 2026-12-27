//! Short fixed codes for what went wrong. The app has the words for them.

use std::io;

use backend_system::operations::OperationError;

pub type Code = &'static str;

pub const DAMAGED: Code = "archive_damaged";
pub const UNKNOWN: Code = "archive_unknown";
pub const NEEDS_PASSWORD: Code = "archive_password";
pub const WRONG_PASSWORD: Code = "archive_wrong_password";
/// Locked in a way that this copy of Windows cannot open.
pub const OTHER_LOCK: Code = "archive_other_lock";
/// It would become suspiciously large.
pub const TOO_LARGE: Code = "archive_too_large";
pub const TOO_MANY: Code = "archive_too_many";
/// A disc image whose real content is in another format inside it.
pub const DISC_ONLY: Code = "archive_disc_only";
pub const READ_ONLY: Code = "archive_read_only";
/// Windows has no part for archives, or an old one.
pub const NO_LIBRARY: Code = "archive_no_library";
pub const CANCELLED: Code = "cancelled";

/// The same codes as for copying files.
pub fn io_code(error: &io::Error) -> Code {
    // `From` takes it whole, and an error with a number is made again without loss.
    let same = error.raw_os_error().map_or_else(|| error.kind().into(), io::Error::from_raw_os_error);
    OperationError::from(same).code()
}

/// Whether going on with other files makes no sense.
pub fn stops_all(code: Code) -> bool {
    matches!(code, "disk_full" | "drive_gone" | "read_only_drive" | TOO_LARGE | CANCELLED)
}
