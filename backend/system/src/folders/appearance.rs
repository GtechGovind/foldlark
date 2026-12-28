//! The icon of one folder, kept in its `desktop.ini` as Windows does it.

use std::{
    fs::{self, OpenOptions},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf, Prefix},
    time::SystemTime,
};

use windows::{
    Win32::{
        Storage::FileSystem::{
            FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES,
        },
        System::Environment::ExpandEnvironmentStringsW,
        UI::Shell::{FCS_FORCEWRITE, FCS_READ, FCSM_ICONFILE, SHFOLDERCUSTOMSETTINGS, SHGetSetFolderCustomSettings},
    },
    core::{HSTRING, PWSTR},
};

use crate::operations::{OperationError, on_com_thread, shell_path};

const LONGEST: usize = 1024;
/// The entry with the name in Windows' language.
const NAME: &[u8] = b"localizedresourcename";

/// The file with the icon and its number there, such as `C:\icons\blue.ico,0`. `None` for the usual icon.
pub(crate) fn folder_icon(folder: &Path) -> Result<Option<String>, OperationError> {
    let folder = HSTRING::from(shell_path(folder)?.as_path());
    on_com_thread(|| {
        let mut file = [0_u16; LONGEST];
        let mut look = icon(PWSTR(file.as_mut_ptr()), LONGEST as u32, 0);
        // SAFETY: Windows writes at most the length we say to `file`, which outlives the call.
        // An error means that the folder has nothing of its own.
        unsafe { SHGetSetFolderCustomSettings(&mut look, &folder, FCS_READ) }.ok()?;
        let length = file.iter().position(|unit| *unit == 0).unwrap_or(LONGEST);
        (length > 0).then(|| format!("{},{}", String::from_utf16_lossy(&file[..length]), look.iIconIndex))
    })
    .map_err(Into::into)
}

/// Gives the folder an icon, written like [`folder_icon`] gives it, or the usual one.
pub(crate) fn set_folder_icon(folder: &Path, look: Option<&str>) -> Result<(), OperationError> {
    let folder = HSTRING::from(shell_path(folder)?.as_path());
    let (file, number) = match look {
        None => (String::new(), 0),
        Some(look) => match look.rsplit_once(',').and_then(|(file, number)| Some((file, number.parse().ok()?))) {
            Some((file, number)) => (file.to_owned(), number),
            None => (look.to_owned(), 0),
        },
    };
    if file.encode_utf16().count() >= LONGEST || file.contains(['\r', '\n', '\0']) {
        return Err(OperationError::NotKept);
    }
    on_com_thread(|| {
        let mut text: Vec<u16> = file.encode_utf16().chain([0]).collect();
        let place = if file.is_empty() { PWSTR::null() } else { PWSTR(text.as_mut_ptr()) };
        let mut look = icon(place, 0, number);
        // SAFETY: the texts live through the call, and `text` has an end mark.
        unsafe { SHGetSetFolderCustomSettings(&mut look, &folder, FCS_FORCEWRITE) }
    })??;
    // Lists look again at what has a new date. Without one, only the icon itself would be old in them.
    let mut options = OpenOptions::new();
    options.access_mode(FILE_WRITE_ATTRIBUTES.0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0);
    let _ =
        options.open(PathBuf::from(folder.to_os_string())).and_then(|folder| folder.set_modified(SystemTime::now()));
    Ok(())
}

/// The icon that someone gave this folder: the file and its number there. `None` for the usual one.
///
/// Folders of Windows such as Documents have one too, but they also have a name of their own in Windows'
/// language, so they are left out. An icon on another PC is not used, unless the folder is there too.
pub fn own_icon(folder: &Path) -> Option<(PathBuf, i32)> {
    let marks = FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_SYSTEM;
    // Without one of them Windows does not look for an icon, so most folders cost no more than this.
    if fs::metadata(folder).ok()?.file_attributes() & marks.0 == 0 || has_windows_name(folder) {
        return None;
    }
    let look = folder_icon(folder).ok()??;
    let (file, number) = look.rsplit_once(',')?;
    let file = folder.join(with_variables(file));
    let is_far = |path: &Path| match path.components().next() {
        Some(Component::Prefix(prefix)) => matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)),
        _ => false,
    };
    (is_far(folder) || !is_far(&file)).then_some((file, number.parse().ok()?))
}

fn has_windows_name(folder: &Path) -> bool {
    let text = fs::read(folder.join("desktop.ini")).unwrap_or_default();
    // It is in UTF-16 or in an older form. Without the zeros both read the same.
    let plain: Vec<u8> = text.into_iter().filter(|byte| *byte != 0).map(|byte| byte.to_ascii_lowercase()).collect();
    plain.windows(NAME.len()).any(|part| part == NAME)
}

/// Fills in `%SystemRoot%` and the like.
fn with_variables(text: &str) -> String {
    let text = HSTRING::from(text);
    let mut full = [0_u16; LONGEST];
    // SAFETY: Windows writes at most the length of `full`, and both outlive the call.
    let length = unsafe { ExpandEnvironmentStringsW(&text, Some(&mut full)) } as usize;
    // The length counts the end mark. More than there is room for, or nothing, means that it did not work.
    match full.get(..length.saturating_sub(1)) {
        Some(full) if !full.is_empty() => String::from_utf16_lossy(full),
        _ => text.to_string_lossy(),
    }
}

fn icon(file: PWSTR, length: u32, number: i32) -> SHFOLDERCUSTOMSETTINGS {
    SHFOLDERCUSTOMSETTINGS {
        dwSize: size_of::<SHFOLDERCUSTOMSETTINGS>() as u32,
        dwMask: FCSM_ICONFILE,
        pszIconFile: file,
        cchIconFile: length,
        iIconIndex: number,
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/folders/appearance.rs"]
mod tests;
