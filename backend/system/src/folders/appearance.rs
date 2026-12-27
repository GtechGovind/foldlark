//! The icon of one folder, kept in its `desktop.ini` as Windows does it.

use std::path::Path;

use windows::{
    Win32::UI::Shell::{FCS_FORCEWRITE, FCS_READ, FCSM_ICONFILE, SHFOLDERCUSTOMSETTINGS, SHGetSetFolderCustomSettings},
    core::{HSTRING, PWSTR},
};

use crate::operations::{OperationError, on_com_thread, shell_path};

const LONGEST: usize = 1024;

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
    Ok(())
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
