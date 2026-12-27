//! Turns paths into the items Windows works with, and back.

use std::{
    ffi::{OsStr, OsString},
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf, Prefix},
};

use windows::{
    Win32::{
        Foundation::ERROR_INVALID_NAME,
        Storage::FileSystem::GetLongPathNameW,
        System::Com::CoTaskMemFree,
        UI::Shell::{IShellItem, SHCreateItemFromParsingName, SHCreateItemFromRelativeName, SIGDN_FILESYSPATH},
    },
    core::{HSTRING, PWSTR, Result},
};

/// The Windows item at `path`. Fails when nothing is there.
pub(crate) fn item_at(path: &Path) -> Result<IShellItem> {
    let path = shell_path(path)?;
    // SAFETY: the text lives until the call returns, and COM is ready on this thread.
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_path()), None) }
}

/// The item called `name` in a folder we already have. Much faster than [`item_at`].
pub(super) fn item_in(folder: &IShellItem, name: &OsStr) -> Result<IShellItem> {
    // SAFETY: the name and the folder live until the call returns.
    unsafe { SHCreateItemFromRelativeName(folder, &HSTRING::from(name), None) }
}

/// Refuses names the shell would read as another file: it drops a dot or space at the end, and what
/// is in front of a colon.
pub(super) fn check_name(name: &OsStr) -> Result<()> {
    let name = name.as_encoded_bytes();
    if matches!(name.last(), Some(b'.' | b' ') | None) || name.contains(&b':') {
        return Err(ERROR_INVALID_NAME.to_hresult().into());
    }
    Ok(())
}

/// Writes `path` the way the shell wants it: only backslashes and no `\\?\` in front.
pub(crate) fn shell_path(path: &Path) -> Result<PathBuf> {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::VerbatimDisk(letter) => plain.push(format!("{}:", char::from(letter))),
                Prefix::VerbatimUNC(server, share) => {
                    let mut start = OsString::from(r"\\");
                    start.extend([server, OsStr::new(r"\"), share]);
                    plain.push(start);
                }
                _ => plain.push(part),
            },
            Component::Normal(name) => {
                check_name(name)?;
                plain.push(name);
            }
            _ => plain.push(part),
        }
    }
    Ok(plain)
}

/// Where `item` is on disk, or `None` when it is not a real file or folder.
pub(super) fn path_of(item: &IShellItem) -> Option<PathBuf> {
    // SAFETY: the item is alive, and the text goes to `take_text`, which frees it.
    let path = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok().map(take_text)?;
    // The shell uses short names such as `LONGNA~1` when a path has more than 260 letters.
    let long = if path.as_encoded_bytes().contains(&b'~') { long_path(&path) } else { None };
    Some(PathBuf::from(long.unwrap_or(path)))
}

fn long_path(path: &OsStr) -> Option<OsString> {
    let mut long = vec![0_u16; 32_768];
    // SAFETY: the text lives through the call, and Windows gets the size of `long`.
    let length = unsafe { GetLongPathNameW(&HSTRING::from(path), Some(&mut long)) } as usize;
    // Zero means that it failed. More than the size cannot happen: no path is longer.
    long.get(..length).filter(|text| !text.is_empty()).map(OsString::from_wide)
}

/// Copies text that Windows allocated, and frees the original.
pub(crate) fn take_text(text: PWSTR) -> OsString {
    if text.is_null() {
        return OsString::new();
    }
    // SAFETY: Windows returned this text with an end mark, and ownership is ours.
    unsafe {
        let copy = OsString::from_wide(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_get_the_form_the_shell_understands() {
        let plain = |path: &str| shell_path(Path::new(path)).ok().map(PathBuf::into_os_string);
        assert_eq!(plain(r"\\?\C:\a\b.txt").unwrap(), r"C:\a\b.txt");
        assert_eq!(plain(r"\\?\UNC\server\share\a").unwrap(), r"\\server\share\a");
        assert_eq!(plain("C:/a/b").unwrap(), r"C:\a\b");
        assert_eq!(plain(r"\\server\share\a").unwrap(), r"\\server\share\a");
    }

    #[test]
    fn a_name_the_shell_would_change_is_refused() {
        assert!(shell_path(Path::new(r"\\?\C:\a\odd.")).is_err());
        assert!(shell_path(Path::new(r"\\?\C:\odd \a")).is_err());
        assert!(check_name(OsStr::new(".gitignore")).is_ok());
    }
}
