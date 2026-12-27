//! Hands a place to File Explorer, for the ones we cannot show ourselves.

use std::{
    env,
    ffi::{OsStr, OsString},
    hash::{DefaultHasher, Hash, Hasher},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::CreateMutexW,
    },
    core::HSTRING,
};

use super::{ShellError, launch::logged};
use crate::operations::shell_path;

/// Opens `place` in File Explorer. A file is shown selected in its folder and is never started.
///
/// `place` is a path, or a Windows name such as `shell:ControlPanelFolder` or `::{…}`.
///
/// This should never come back to us. explorer.exe shows the place itself instead of asking which program opens
/// folders, and [`super::takeover`] never registers us for the special places.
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

/// Like [`open_in_file_explorer`], for a program that ends afterwards. Fails when the same place is being
/// passed on already: then File Explorer has given it back to us, and going on would never end.
pub fn pass_on(place: &OsStr) -> Result<(), ShellError> {
    let _mark = Mark::set(place)?;
    open_in_file_explorer(place)?;
    thread::sleep(COMES_BACK);
    Ok(())
}

/// A place that comes back does so within this time.
const COMES_BACK: Duration = Duration::from_secs(2);

/// Shows other copies of the app that a place is being passed on. Windows removes it with the process.
struct Mark(HANDLE);

impl Mark {
    fn set(place: &OsStr) -> Result<Self, ShellError> {
        let mut hash = DefaultHasher::new();
        place.to_string_lossy().to_lowercase().hash(&mut hash);
        let name = HSTRING::from(format!(r"Local\RustExplorer-passed-on-{:x}", hash.finish()));
        // SAFETY: the name outlives the call. The error is read before anything else can change it.
        let (mark, exists) = unsafe { (CreateMutexW(None, false, &name)?, GetLastError() == ERROR_ALREADY_EXISTS) };
        let mark = Self(mark);
        if exists { Err(ShellError::Failed) } else { Ok(mark) }
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        // SAFETY: made by us and closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Places that only File Explorer can show: `shell:…`, `::{…}`, saved searches, phones, and a whole
/// server without one of its folders. Looks at the text alone.
pub fn is_special(place: &OsStr) -> bool {
    let text = place.to_string_lossy();
    let starts = |with: &str| text.get(..with.len()).is_some_and(|start| start.eq_ignore_ascii_case(with));
    let server = text.strip_prefix(r"\\").filter(|rest| !rest.starts_with(['?', '.']));
    ["shell:", "::{", "search-ms:"].into_iter().any(starts)
        || server.is_some_and(|rest| !rest.trim_end_matches('\\').contains('\\'))
}

/// What explorer.exe gets. It reads its command line in its own way, so we add the quotes.
fn argument(place: &OsStr) -> Result<OsString, ShellError> {
    let bytes = place.as_encoded_bytes();
    // A quote cannot be in a real path. It could only add commands of its own.
    if bytes.contains(&b'"') {
        return Err(ShellError::NotFound);
    }
    let special = is_special(place);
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
