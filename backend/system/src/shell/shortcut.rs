//! Reads and changes shortcuts, the files that end in `.lnk`.

use std::path::Path;

use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ, STGM_READWRITE},
        UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink},
    },
    core::{HSTRING, Interface, Result},
};

use crate::operations::{OperationError, change_safely, on_com_thread, shell_path};

/// Windows cuts longer texts itself.
const LONGEST: usize = 32 << 10;

/// What a shortcut says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortcutPart {
    /// The file or folder it opens. A shortcut to a page of Windows has none.
    Target,
    Arguments,
    /// Where the program starts.
    Folder,
    Comment,
}

/// The text of one part, as it was written. Nothing is searched or repaired.
pub(crate) fn read_shortcut(path: &Path, part: ShortcutPart) -> std::result::Result<Option<String>, OperationError> {
    Ok(on_com_thread(|| -> Result<Option<String>> {
        let link = open(path, false)?;
        let mut text = vec![0; LONGEST];
        // SAFETY: each call writes at most the length of `text`, with an end mark.
        unsafe {
            match part {
                ShortcutPart::Target => link.GetPath(&mut text, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32),
                ShortcutPart::Arguments => link.GetArguments(&mut text),
                ShortcutPart::Folder => link.GetWorkingDirectory(&mut text),
                ShortcutPart::Comment => link.GetDescription(&mut text),
            }
        }?;
        let length = text.iter().position(|unit| *unit == 0).unwrap_or(text.len());
        Ok((length > 0).then(|| String::from_utf16_lossy(&text[..length])))
    })??)
}

/// Changes one part. The shortcut stays whole when something goes wrong.
pub(crate) fn write_shortcut(
    path: &Path,
    part: ShortcutPart,
    text: Option<&str>,
) -> std::result::Result<(), OperationError> {
    if part == ShortcutPart::Target && text.is_none() {
        return Err(OperationError::NotKept);
    }
    let text = HSTRING::from(text.unwrap_or_default());
    change_safely(path, &|copy| {
        Ok(on_com_thread(|| -> Result<()> {
            let link = open(copy, true)?;
            // SAFETY: the texts live through the calls. The last one writes the whole shortcut to `copy`.
            unsafe {
                match part {
                    ShortcutPart::Target => link.SetPath(&text),
                    ShortcutPart::Arguments => link.SetArguments(&text),
                    ShortcutPart::Folder => link.SetWorkingDirectory(&text),
                    ShortcutPart::Comment => link.SetDescription(&text),
                }?;
                link.cast::<IPersistFile>()?.Save(&HSTRING::from(shell_path(copy)?.as_path()), false)
            }
        })??)
    })
}

fn open(path: &Path, to_change: bool) -> Result<IShellLinkW> {
    let path = HSTRING::from(shell_path(path)?.as_path());
    // SAFETY: COM is ready on this thread, and the text lives through the call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&path, if to_change { STGM_READWRITE } else { STGM_READ })?;
        Ok(link)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shell/shortcut.rs"]
mod tests;
