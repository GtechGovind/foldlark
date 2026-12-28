//! Starts a program that the user chose, with arguments that no command line reads.

use std::{
    ffi::OsString,
    io,
    path::Path,
    process::{Child, Command, Stdio},
};

use windows::Win32::Foundation::ERROR_ELEVATION_REQUIRED;

use super::ShellError;

/// Starts `program` in `folder`. For a batch file, names that it could read as a command are refused.
pub fn start_program(program: &Path, arguments: &[OsString], folder: &Path) -> Result<Child, ShellError> {
    let started = Command::new(program).args(arguments).current_dir(folder).stdin(Stdio::null()).spawn();
    started.map_err(|error| match error {
        error if error.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED.0 as i32) => ShellError::NeedsAdmin,
        error if error.kind() == io::ErrorKind::InvalidInput => ShellError::UnsafeName,
        error => error.into(),
    })
}

#[cfg(test)]
#[path = "../../tests/unit/shell/own.rs"]
mod tests;
