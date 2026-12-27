//! Hands a place to File Explorer, for the ones we cannot show ourselves.

use std::{
    env,
    ffi::{OsStr, OsString},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

use super::{ShellError, launch::logged};
use crate::operations::shell_path;

/// Opens `place` in File Explorer. A file is shown selected in its folder and is never started.
///
/// `place` is a path, or a Windows name such as `shell:ControlPanelFolder` or `::{…}`.
pub fn open_in_file_explorer(place: &OsStr) -> Result<(), ShellError> {
    logged(|| {
        let argument = argument(place)?;
        // The full path, so that no other explorer.exe can take its place.
        let explorer = PathBuf::from(env::var_os("SystemRoot").ok_or(ShellError::Failed)?).join("explorer.exe");
        // Not waited for: the window belongs to the user from here on.
        Command::new(explorer).raw_arg(argument).spawn()?;
        Ok(())
    })
}

/// What explorer.exe gets. It reads its command line in its own way, so we add the quotes.
fn argument(place: &OsStr) -> Result<OsString, ShellError> {
    let bytes = place.as_encoded_bytes();
    // A quote cannot be in a real path. It could only add commands of its own.
    if bytes.contains(&b'"') {
        return Err(ShellError::NotFound);
    }
    let special = bytes.starts_with(b"shell:") || bytes.starts_with(b"::{");
    // For a wrong path, or one with `/` or `\\?\`, explorer.exe would open Documents and not say so.
    let start = if special || Path::new(place).metadata()?.is_dir() { "\"" } else { "/select,\"" };
    let mut argument = OsString::from(start);
    argument.push(if special { place.into() } else { shell_path(Path::new(place))? });
    argument.push("\"");
    Ok(argument)
}

#[cfg(test)]
#[path = "../../tests/unit/shell/explorer.rs"]
mod tests;
