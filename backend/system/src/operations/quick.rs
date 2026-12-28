//! Renames one item directly, without Windows' copy engine, which is far too slow for thousands of names.

use std::path::Path;

use windows::{
    Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW},
    core::HSTRING,
};

use super::OperationError;
use crate::folders::long_path;

/// Gives `from` the path `to` on the same drive. Never replaces and never copies.
///
/// Writes nothing to the log, because it is one of many. The caller logs them together.
pub fn rename_quickly(from: &Path, to: &Path) -> Result<(), OperationError> {
    let long = |path: &Path| long_path(path).map(|path| HSTRING::from(path.as_path()));
    let (Ok(from), Ok(to)) = (long(from), long(to)) else { return Err(OperationError::BadName) };
    // SAFETY: both paths outlive the call. Without flags Windows refuses a name that is taken.
    Ok(unsafe { MoveFileExW(&from, &to, MOVE_FILE_FLAGS(0)) }?)
}

#[cfg(test)]
#[path = "../../tests/unit/operations/quick.rs"]
mod tests;
